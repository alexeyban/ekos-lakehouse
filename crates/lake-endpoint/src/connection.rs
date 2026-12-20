//! One client: its sign-in, its settings, its queries.

use crate::access::Role;
use crate::errors::{error, fatal, of_query};
use crate::functions;
use crate::meaning::sent;
use crate::server::{Server, VERSION};
use crate::statement::Statement;
use crate::stop::stoppable;
use arrow_pg::datatypes::df::deserialize_parameters;
use arrow_pg::datatypes::{arrow_schema_to_pg_fields, encode_recordbatch, into_pg_type};
use async_trait::async_trait;
use datafusion::arrow::array::{ArrayRef, AsArray, RecordBatch, StringArray};
use datafusion::arrow::compute::{CastOptions, cast_with_options};
use datafusion::arrow::datatypes::{DataType, Schema, SchemaRef};
use datafusion::common::tree_node::{TreeNode, TreeNodeRecursion};
use datafusion::error::DataFusionError;
use datafusion::logical_expr::LogicalPlan;
use datafusion::physical_plan::execute_stream;
use datafusion::prelude::{Expr, SessionContext};
use datafusion::sql::parser::Statement as DfStatement;
use ekos_lakehouse_engine::session::queries_only;
use futures::{Sink, Stream, StreamExt};
use pgwire::api::auth::sasl::SASLAuthStartupHandler;
use pgwire::api::auth::{DefaultServerParameterProvider, StartupHandler};
use pgwire::api::cancel::CancelHandler;
use pgwire::api::portal::{Format, Portal};
use pgwire::api::query::{ExtendedQueryHandler, SimpleQueryHandler};
use pgwire::api::results::{DataRowEncoder, FieldInfo, QueryResponse, Response, Tag};
use pgwire::api::stmt::QueryParser;
use pgwire::api::store::PortalStore;
use pgwire::api::{
    ClientInfo, ClientPortalStore, PgWireConnectionState, PgWireServerHandlers,
    PidSecretKeyGenerator, RandomPidSecretKeyGenerator, Type,
};
use pgwire::error::{PgWireError, PgWireResult};
use pgwire::messages::cancel::CancelRequest;
use pgwire::messages::data::DataRow;
use pgwire::messages::response::TransactionStatus;
use pgwire::messages::startup::SecretKey;
use pgwire::messages::{PgWireBackendMessage, PgWireFrontendMessage};
use pgwire::types::format::FormatOptions;
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, mpsc};
use tokio::task::JoinHandle;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

/// What a query is until it runs: its plan, and the columns the client was told of.
#[derive(Debug, Clone)]
pub enum Prepared {
    Query {
        plan: Arc<LogicalPlan>,
        columns: SchemaRef,
        /// The parameters `$1`, `$2`, …, in order.
        parameters: Vec<Option<DataType>>,
    },
    Other(Statement),
    Empty,
}

struct SignedIn {
    user: String,
    role: Arc<Role>,
    ctx: SessionContext,
}

/// The state of one connection. It is also every handler `pgwire` asks for.
pub struct Connection {
    server: Arc<Server>,
    signed_in: OnceLock<SignedIn>,
    settings: Arc<Mutex<BTreeMap<String, String>>>,
    running: Mutex<CancellationToken>,
    pid: OnceLock<i32>,
}

impl Drop for Connection {
    fn drop(&mut self) {
        if let Some(pid) = self.pid.get() {
            self.server.forget(*pid);
        }
        self.cancel();
    }
}

/// A running query's share: the place it holds among its role's, until when, and how to stop it.
#[derive(Clone)]
struct Turn {
    place: Arc<OwnedSemaphorePermit>,
    until: Instant,
    stop: CancellationToken,
}

fn timed_out() -> PgWireError {
    error("57014", "canceling statement due to statement timeout")
}

impl Turn {
    /// Waits for `f`, but not past the time limit or a cancel.
    async fn of<T>(&self, f: impl Future<Output = T>) -> PgWireResult<T> {
        tokio::select! {
            biased;
            () = self.stop.cancelled() => Err(PgWireError::QueryCanceled),
            () = tokio::time::sleep_until(self.until) => Err(timed_out()),
            r = f => Ok(r),
        }
    }
}

impl Connection {
    pub fn new(server: Arc<Server>) -> Connection {
        Connection {
            server,
            signed_in: OnceLock::new(),
            settings: Arc::default(),
            running: Mutex::default(),
            pid: OnceLock::new(),
        }
    }

    pub fn cancel(&self) {
        self.running.lock().unwrap().cancel();
    }

    /// Asked before anything else on every statement. `pgwire` lets no statement through before a
    /// sign-in, as long as each error of the sign-in ends the connection; this does not depend on that.
    fn me(&self) -> PgWireResult<&SignedIn> {
        self.signed_in
            .get()
            .ok_or_else(|| fatal("28000", "not signed in"))
    }

    fn timeout(&self, role: &Role) -> Duration {
        let s = self.settings.lock().unwrap();
        let own = s.get("statement_timeout").and_then(|v| milliseconds(v));
        match own {
            Some(ms) if ms > 0 => role.timeout.min(Duration::from_millis(ms)),
            _ => role.timeout,
        }
    }

    async fn turn(&self) -> PgWireResult<Turn> {
        let me = self.me()?;
        let stop = CancellationToken::new();
        *self.running.lock().unwrap() = stop.clone();
        let until = Instant::now() + self.timeout(&me.role);
        let place = tokio::select! {
            () = stop.cancelled() => return Err(PgWireError::QueryCanceled),
            p = tokio::time::timeout_at(until, me.role.turns.clone().acquire_owned()) => p,
        };
        let Ok(Ok(place)) = place else {
            return Err(error(
                "53300",
                "the role's other queries took all of the time limit",
            ));
        };
        Ok(Turn {
            place: Arc::new(place),
            until,
            stop,
        })
    }

    async fn plan(&self, s: &Statement) -> PgWireResult<Prepared> {
        let Statement::Query(ast, instead) = s else {
            return Ok(Prepared::Other(s.clone()));
        };
        let (ctx, ast, instead) = (self.me()?.ctx.clone(), ast.clone(), instead.clone());
        let mut work = Work(
            self.server.work.spawn(async move {
                match (planned(&ctx, ast).await, instead) {
                    (Err(e), Some(i)) => {
                        tracing::debug!("a question about the catalog has no rows: {e}");
                        planned(&ctx, i).await
                    }
                    (r, _) => r,
                }
            }),
            CancellationToken::new(),
        );
        (&mut work.0)
            .await
            .unwrap_or_else(|_| Err(error("XX000", "the statement could not be planned")))
    }

    /// A connection of someone who signed in another way than `pgwire`'s.
    pub fn of(server: Arc<Server>, user: &str) -> PgWireResult<Connection> {
        let c = Connection::new(server);
        c.signed(user)?;
        Ok(c)
    }

    /// Gives the user a session with the role's schemas and limits. Only after a sign-in.
    fn signed(&self, user: &str) -> PgWireResult<()> {
        let role = self.server.users.role(user);
        let role = role.ok_or_else(|| fatal("28000", "this user has no role"))?;
        let ctx = self.server.session(&role).map_err(of_query)?;
        search(&ctx, "public");
        current_setting(&ctx, self.settings.clone());
        for f in ["session_user", "current_user", "pg_get_userbyid"] {
            functions::constant(&ctx, f, Some(user.into()));
        }
        let user = user.to_string();
        let _ = self.signed_in.set(SignedIn { user, role, ctx });
        Ok(())
    }

    /// Starts a query, and gives its rows as `convert` makes them, under the role's limits.
    async fn start<T: Send + 'static>(
        &self,
        plan: LogicalPlan,
        convert: impl Fn(RecordBatch) -> PgWireResult<Vec<T>> + Send + Sync + 'static,
        turn: Turn,
    ) -> PgWireResult<impl Stream<Item = PgWireResult<T>> + Send + 'static> {
        let me = self.me()?;
        let (made, mut making) = mpsc::channel(2);
        let stop = CancellationToken::new();
        let work = self.server.work.spawn(make(
            me.ctx.clone(),
            plan,
            convert,
            made,
            (turn.place.clone(), stop.clone()),
        ));
        let work = Work(work, stop);
        // An error before the first row is the statement's answer, not a broken result.
        let first = turn.of(making.recv()).await?.transpose()?;
        let (to, from) = mpsc::channel(2);
        let user = me.user.clone();
        tokio::spawn(async move {
            let began = Instant::now();
            let how = send(first, making, work, turn, to).await;
            // Never the statement: its values may be a person's.
            tracing::info!("{user}: {how}, {:.3} s", began.elapsed().as_secs_f64());
        });
        let from = futures::stream::unfold(from, |mut f| async { Some((f.recv().await?, f)) });
        Ok(from.flat_map(|chunk: Chunk<T>| {
            futures::stream::iter(match chunk {
                Ok((_, rows)) => rows.into_iter().map(Ok).collect::<Vec<_>>(),
                Err(e) => vec![Err(e)],
            })
        }))
    }

    async fn run(
        &self,
        plan: LogicalPlan,
        columns: SchemaRef,
        format: &Format,
        options: Arc<FormatOptions>,
        turn: Turn,
    ) -> PgWireResult<Response> {
        let fields = Arc::new(arrow_schema_to_pg_fields(&columns, format, Some(options))?);
        let told = fields.clone();
        let encode = move |b| encoded(&b, &columns, &told);
        let rows = self.start(plan, encode, turn).await?;
        Ok(Response::Query(QueryResponse::new(fields, rows)))
    }

    /// The one query in `sql`, planned; its statement's refusal when it is another thing.
    pub async fn query(
        &self,
        sql: &str,
    ) -> PgWireResult<(Arc<LogicalPlan>, SchemaRef, Vec<Option<DataType>>)> {
        self.me()?;
        let mut all = self.server.reader.read(sql)?;
        if all.len() > 1 {
            return Err(error("42601", "one statement at a time"));
        }
        let limit = self.timeout(&self.me()?.role);
        let plan = match all.pop() {
            Some(s) => tokio::time::timeout(limit, self.plan(&s))
                .await
                .map_err(|_| timed_out())??,
            None => return Err(error("42601", "there is no statement")),
        };
        match plan {
            Prepared::Query {
                plan,
                columns,
                parameters,
            } => Ok((plan, columns, parameters)),
            _ => Err(error("0A000", "only a query has an answer here")),
        }
    }

    /// A query's rows as they are, in the columns told of.
    pub async fn batches(
        &self,
        plan: LogicalPlan,
        columns: SchemaRef,
    ) -> PgWireResult<impl Stream<Item = PgWireResult<RecordBatch>> + Send + 'static> {
        let turn = self.turn().await?;
        self.start(plan, move |b| Ok(vec![as_told(&b, &columns)?]), turn)
            .await
    }

    /// A statement about the session, with no plan.
    fn other(&self, s: &Statement) -> PgWireResult<Response> {
        let me = self.me()?;
        let done = |t: &str| Ok(Response::Execution(Tag::new(t)));
        match s {
            Statement::Begin => Ok(Response::TransactionStart(Tag::new("BEGIN"))),
            Statement::Commit => Ok(Response::TransactionEnd(Tag::new("COMMIT"))),
            Statement::Rollback => Ok(Response::TransactionEnd(Tag::new("ROLLBACK"))),
            Statement::Nothing(t) => done(t),
            Statement::Deallocate(_) => done("DEALLOCATE"),
            Statement::Reset(t) => {
                self.settings.lock().unwrap().clear();
                search(&me.ctx, "public");
                done(t)
            }
            Statement::Set { name, value } => {
                self.set(me, name, value.as_deref())?;
                done("SET")
            }
            Statement::Show(name) => self.show(name),
            Statement::Query(..) => Err(error("XX000", "a query came without its plan")),
        }
    }

    fn set(&self, me: &SignedIn, name: &str, value: Option<&str>) -> PgWireResult<()> {
        let bad = |why: &str| Err(error("22023", format!("{name}: {why}")));
        let v = value.unwrap_or_default();
        match name {
            _ if value.is_none() => {}
            "search_path" => {
                let of: Vec<&str> = v
                    .split(',')
                    .map(|s| s.trim().trim_matches('"'))
                    .filter(|s| !matches!(*s, "" | "$user" | "public" | "pg_catalog"))
                    .collect();
                if of.len() > 1 {
                    return bad("only one schema is supported here");
                }
                search(&me.ctx, of.first().unwrap_or(&"public"));
            }
            "statement_timeout" if milliseconds(v).is_none() => return bad("not a time"),
            "timezone"
                if !matches!(
                    v.to_uppercase().as_str(),
                    "UTC" | "ETC/UTC" | "GMT" | "0" | "+00:00"
                ) =>
            {
                return bad("times are in UTC here, and no other zone is supported");
            }
            "client_encoding"
                if !matches!(v.to_uppercase().as_str(), "UTF8" | "UTF-8" | "UNICODE") =>
            {
                return bad("only UTF8 is supported");
            }
            "datestyle" if !v.to_uppercase().starts_with("ISO") => {
                return bad("only ISO is supported");
            }
            "standard_conforming_strings" if !matches!(v, "on" | "true") => {
                return bad("only `on` is supported");
            }
            "default_transaction_read_only" | "transaction_read_only"
                if !matches!(v.to_lowercase().as_str(), "on" | "true" | "1") =>
            {
                return Err(error("25006", "the lakehouse is read-only here"));
            }
            "statement_timeout"
            | "timezone"
            | "client_encoding"
            | "datestyle"
            | "standard_conforming_strings"
            | "default_transaction_read_only"
            | "transaction_read_only"
            | "application_name"
            | "extra_float_digits"
            | "client_min_messages"
            | "intervalstyle"
            | "lock_timeout"
            | "idle_in_transaction_session_timeout"
            | "bytea_output"
            | "jit"
            | "default_transaction_isolation" => {}
            _ => {
                return Err(error(
                    "42704",
                    format!("the setting \"{name}\" cannot be changed here"),
                ));
            }
        }
        let mut s = self.settings.lock().unwrap();
        match value {
            Some(v) => {
                s.insert(name.into(), v.into());
            }
            None => {
                s.remove(name);
                if name == "search_path" {
                    search(&me.ctx, "public");
                }
            }
        }
        Ok(())
    }

    fn show(&self, name: &str) -> PgWireResult<Response> {
        let own = self.settings.lock().unwrap().get(name).cloned();
        let Some(plain) = plain(name) else {
            return Err(error(
                "42704",
                format!("there is no setting \"{name}\" here"),
            ));
        };
        let column = match name {
            "transaction isolation level" => "transaction_isolation",
            n => n,
        };
        let fields = Arc::new(vec![FieldInfo::new(
            column.into(),
            None,
            None,
            Type::TEXT,
            pgwire::api::results::FieldFormat::Text,
        )]);
        let mut row = DataRowEncoder::new(fields.clone());
        row.encode_field(&Some(own.unwrap_or_else(|| plain.to_string())))?;
        let rows = futures::stream::iter([Ok(row.take_row())]);
        Ok(Response::Query(QueryResponse::new(fields, rows)))
    }
}

/// The plan of a query. This is where it is decided that nothing is written.
async fn planned(
    ctx: &SessionContext,
    ast: Box<datafusion::sql::sqlparser::ast::Statement>,
) -> PgWireResult<Prepared> {
    let state = ctx.state();
    let plan = state
        .statement_to_plan(DfStatement::Statement(ast))
        .await
        .map_err(of_query)?;
    queries_only().verify_plan(&plan).map_err(|_| {
        error(
            "25006",
            "this statement would write: the lakehouse is read-only here",
        )
    })?;
    // The types a query gives are settled by the analyzer; the first plan has others.
    let typed = state
        .analyzer()
        .execute_and_check(plan.clone(), &state.config_options().clone(), |_, _| {})
        .map_err(of_query)?;
    let mut parameters: Vec<(usize, Option<DataType>)> = typed
        .get_parameter_types()
        .or_else(|_| plan.get_parameter_types())
        .map_err(of_query)?
        .into_iter()
        .filter_map(|(k, t)| Some((k.strip_prefix('$')?.parse().ok()?, t)))
        .collect();
    parameters.sort_by_key(|(i, _)| *i);
    let cast = cast_parameters(&plan).map_err(of_query)?;
    for (i, t) in &mut parameters {
        *t = t.take().or_else(|| cast.get(i).cloned());
    }
    Ok(Prepared::Query {
        columns: Arc::new(Schema::new(
            typed
                .schema()
                .fields()
                .iter()
                .map(|f| sent(f))
                .collect::<Vec<_>>(),
        )),
        plan: Arc::new(plan),
        parameters: parameters.into_iter().map(|(_, t)| t).collect(),
    })
}

/// The types of parameters written with one, as `$1::bigint`: DataFusion looks only at what a parameter is
/// compared with.
fn cast_parameters(plan: &LogicalPlan) -> Result<BTreeMap<usize, DataType>, DataFusionError> {
    let mut out = BTreeMap::new();
    plan.apply_with_subqueries(|node| {
        node.apply_expressions(|e| {
            e.apply(|e| {
                if let Expr::Cast(c) = e
                    && let Expr::Placeholder(p) = c.expr.as_ref()
                    && let Some(i) = p.id.strip_prefix('$').and_then(|i| i.parse().ok())
                {
                    out.insert(i, c.field.data_type().clone());
                }
                Ok(TreeNodeRecursion::Continue)
            })
        })
    })?;
    Ok(out)
}

/// The schema of a table named without one.
fn search(ctx: &SessionContext, schema: &str) {
    functions::constant(ctx, "current_schema", Some(schema.into()));
    let state = ctx.state_ref();
    let mut state = state.write();
    state.config_mut().options_mut().catalog.default_schema = schema.into();
}

/// A setting nobody has changed.
fn plain(name: &str) -> Option<&'static str> {
    Some(match name {
        "transaction isolation level"
        | "transaction_isolation"
        | "default_transaction_isolation" => "read committed",
        "transaction_read_only"
        | "default_transaction_read_only"
        | "integer_datetimes"
        | "standard_conforming_strings" => "on",
        "server_version" => VERSION,
        "server_version_num" => "160006",
        "server_encoding" | "client_encoding" => "UTF8",
        "timezone" | "time zone" => "UTC",
        "datestyle" => "ISO, MDY",
        "intervalstyle" => "postgres",
        "search_path" => "\"$user\", public",
        "max_identifier_length" => "63",
        "statement_timeout" => "0",
        "extra_float_digits" => "1",
        "application_name" => "",
        _ => return None,
    })
}

/// `current_setting('search_path')`, as `SHOW` has it.
fn current_setting(ctx: &SessionContext, settings: Arc<Mutex<BTreeMap<String, String>>>) {
    functions::function(ctx, "current_setting", DataType::Utf8, move |a, _| {
        let names = cast_with_options(&a[0], &DataType::Utf8, &CastOptions::default())?;
        let own = settings.lock().unwrap();
        let all: StringArray = names
            .as_string::<i32>()
            .iter()
            .map(|n| {
                let n = n?.to_lowercase();
                own.get(&n).cloned().or_else(|| plain(&n).map(String::from))
            })
            .collect();
        Ok(Arc::new(all))
    });
}

/// A time as PostgreSQL's settings write it: `5000`, `5s`, `2min`.
fn milliseconds(v: &str) -> Option<u64> {
    let v = v.trim();
    let at = v.find(|c: char| !c.is_ascii_digit()).unwrap_or(v.len());
    let n: u64 = v[..at].parse().ok()?;
    let unit = match v[at..].trim() {
        "" | "ms" => 1,
        "s" => 1000,
        "min" => 60_000,
        "h" => 3_600_000,
        _ => return None,
    };
    n.checked_mul(unit)
}

/// A batch in the columns the client was told of before the query ran.
fn as_told(b: &RecordBatch, columns: &SchemaRef) -> PgWireResult<RecordBatch> {
    let strict = CastOptions {
        safe: false,
        ..Default::default()
    };
    let given: Vec<ArrayRef> = b
        .columns()
        .iter()
        .zip(columns.fields())
        .map(|(a, f)| cast_with_options(a, f.data_type(), &strict))
        .collect::<Result<_, _>>()
        .map_err(|e| of_query(e.into()))?;
    let options =
        datafusion::arrow::array::RecordBatchOptions::new().with_row_count(Some(b.num_rows()));
    RecordBatch::try_new_with_options(columns.clone(), given, &options)
        .map_err(|e| of_query(e.into()))
}

/// The rows of a batch as they go to a PostgreSQL client.
fn encoded(
    b: &RecordBatch,
    columns: &SchemaRef,
    fields: &Arc<Vec<FieldInfo>>,
) -> PgWireResult<Vec<DataRow>> {
    encode_recordbatch(fields.clone(), as_told(b, columns)?).collect()
}

/// Rows, and what they became for the client.
type Chunk<T> = PgWireResult<(usize, Vec<T>)>;

/// A task among the server's workers, stopped when it is no longer waited for.
struct Work<T>(JoinHandle<T>, CancellationToken);

impl<T> Drop for Work<T> {
    fn drop(&mut self) {
        self.1.cancel();
        self.0.abort();
    }
}

/// Runs a query on the workers. Its place among its role's is given back when this task is over.
async fn make<T: Send>(
    ctx: SessionContext,
    plan: LogicalPlan,
    convert: impl Fn(RecordBatch) -> PgWireResult<Vec<T>> + Send,
    to: mpsc::Sender<Chunk<T>>,
    (_place, stop): (Arc<OwnedSemaphorePermit>, CancellationToken),
) {
    let started = async {
        let df = ctx.execute_logical_plan(plan).await?;
        let task = Arc::new(df.task_ctx());
        let plan = stoppable(df.create_physical_plan().await?, &stop)?;
        execute_stream(plan, task)
    };
    let mut rows = match started.await {
        Ok(r) => r,
        Err(e) => {
            let _ = to.send(Err(of_query(e))).await;
            return;
        }
    };
    while let Some(b) = rows.next().await {
        let chunk = match b {
            Ok(b) => {
                let n = b.num_rows();
                convert(b).map(|c| (n, c))
            }
            Err(e) => Err(of_query(e)),
        };
        let last = chunk.is_err();
        if to.send(chunk).await.is_err() || last {
            return;
        }
    }
}

/// Hands a query's rows to its client. It runs beside the connections and not among the workers, so the
/// time limit holds when every worker is busy. A client that stops reading fills the channel, and the
/// limit then ends the query: it cannot hold its role's place for ever.
async fn send<T: Send>(
    first: Option<(usize, Vec<T>)>,
    mut making: mpsc::Receiver<Chunk<T>>,
    work: Work<()>,
    turn: Turn,
    to: mpsc::Sender<Chunk<T>>,
) -> String {
    let mut rows = 0;
    let mut next = first.map(Ok);
    loop {
        let Some(chunk) = next else {
            return format!("{rows} rows");
        };
        let failed = match &chunk {
            Ok((n, _)) => {
                rows += n;
                None
            }
            Err(e) => Some(format!("failed, {e}")),
        };
        let sent = turn.of(to.send(chunk)).await;
        if let Some(why) = failed {
            return why;
        }
        next = match sent {
            Ok(Err(_)) => return format!("the client left after {rows} rows"),
            Ok(Ok(())) => turn
                .of(making.recv())
                .await
                .unwrap_or_else(|e| Some(Err(e))),
            Err(e) => {
                // The query is let go first: the client may take its time to read the reason.
                drop((work, making, turn));
                let why = format!("stopped, {e}");
                let _ = to.send(Err(e)).await;
                return why;
            }
        };
    }
}

/// What `pgwire` is given: the connection, shared with the server's list of running ones.
#[derive(Clone)]
pub struct Handlers {
    pub connection: Arc<Connection>,
    pub sign_in: Arc<SignIn>,
}

impl Handlers {
    pub fn new(server: Arc<Server>) -> Handlers {
        let connection = Arc::new(Connection::new(server.clone()));
        let mut p = DefaultServerParameterProvider::default();
        p.server_version = server.version().into();
        p.is_superuser = false;
        p.default_transaction_read_only = true;
        p.time_zone = "UTC".into();
        let sasl = SASLAuthStartupHandler::new(Arc::new(p))
            .with_scram(server.scram())
            .with_pid_secret_key_generator(Arc::new(Numbers {
                connection: connection.clone(),
                random: RandomPidSecretKeyGenerator::default(),
            }));
        let sign_in = Arc::new(SignIn {
            connection: connection.clone(),
            sasl,
        });
        Handlers {
            connection,
            sign_in,
        }
    }
}

struct Numbers {
    connection: Arc<Connection>,
    random: RandomPidSecretKeyGenerator,
}

impl PidSecretKeyGenerator for Numbers {
    fn generate(&self, client: &dyn ClientInfo) -> (i32, SecretKey) {
        let (_, key) = self.random.generate(client);
        let pid = self.connection.server.remember(&self.connection, &key);
        let _ = self.connection.pid.set(pid);
        (pid, key)
    }
}

pub struct SignIn {
    connection: Arc<Connection>,
    sasl: SASLAuthStartupHandler<DefaultServerParameterProvider>,
}

#[async_trait]
impl StartupHandler for SignIn {
    async fn on_startup<C>(&self, client: &mut C, m: PgWireFrontendMessage) -> PgWireResult<()>
    where
        C: ClientInfo + Sink<PgWireBackendMessage> + Unpin + Send + Sync,
        C::Error: Debug,
        PgWireError: From<<C as Sink<PgWireBackendMessage>>::Error>,
    {
        if !client.is_secure() && !client.socket_addr().ip().is_loopback() {
            return Err(fatal(
                "28000",
                "this server takes only encrypted connections (sslmode=require)",
            ));
        }
        if let PgWireFrontendMessage::Startup(s) = &m {
            let user = s.parameters.get("user");
            let database = s.parameters.get("database").or(user);
            if user.is_none() {
                return Err(PgWireError::UserNameRequired);
            }
            if database.is_none_or(|d| d != ekos_lakehouse_engine::session::CATALOG) {
                return Err(fatal("3D000", "there is one database here, `iceberg`"));
            }
        }
        let r = self.sasl.on_startup(client, m).await;
        if r.is_err() {
            // A guess costs time; a connection tries once.
            tokio::time::sleep(Duration::from_millis(300)).await;
            tracing::warn!("a sign-in failed from {}", client.socket_addr());
            return r;
        }
        if matches!(client.state(), PgWireConnectionState::ReadyForQuery) {
            let user = client.metadata().get("user").cloned().unwrap_or_default();
            self.connection.signed(&user)?;
            let role = &self.connection.me()?.role.name;
            tracing::info!("{user} signed in as {role} from {}", client.socket_addr());
        }
        Ok(())
    }
}

#[async_trait]
impl CancelHandler for Connection {
    async fn on_cancel_request(&self, r: CancelRequest) {
        self.server.cancel(r.pid, &r.secret_key);
    }
}

fn failed<C: ClientInfo>(client: &C, s: &Statement) -> PgWireResult<()> {
    let ends = matches!(
        s,
        Statement::Commit | Statement::Rollback | Statement::Nothing("ROLLBACK")
    );
    if client.transaction_status() == TransactionStatus::Error && !ends {
        return Err(error(
            "25P02",
            "current transaction is aborted, commands ignored until end of transaction block",
        ));
    }
    Ok(())
}

#[async_trait]
impl SimpleQueryHandler for Connection {
    async fn do_query<C>(&self, client: &mut C, sql: &str) -> PgWireResult<Vec<Response>>
    where
        C: ClientInfo + ClientPortalStore + Sink<PgWireBackendMessage> + Unpin + Send + Sync,
        C::PortalStore: PortalStore,
        C::Error: Debug,
        PgWireError: From<<C as Sink<PgWireBackendMessage>>::Error>,
    {
        self.me()?;
        let all = self.server.reader.read(sql)?;
        if all.is_empty() {
            return Ok(vec![Response::EmptyQuery]);
        }
        let options = Arc::new(FormatOptions::from_client_metadata(client.metadata()));
        // One place for the whole text: its answers are read one after the other, after they all began.
        let mut turn = None;
        let mut out = vec![];
        for s in all {
            failed(client, &s)?;
            if let Statement::Deallocate(n) = &s {
                client.portal_store().rm_statement(n);
            }
            if !matches!(s, Statement::Query(..)) {
                out.push(self.other(&s)?);
                continue;
            }
            let turn = match &turn {
                Some(t) => Turn::clone(t),
                None => turn.insert(self.turn().await?).clone(),
            };
            let Prepared::Query { plan, columns, .. } = turn.of(self.plan(&s)).await?? else {
                continue;
            };
            let plan = Arc::unwrap_or_clone(plan);
            let text = &Format::UnifiedText;
            out.push(self.run(plan, columns, text, options.clone(), turn).await?);
        }
        Ok(out)
    }
}

#[async_trait]
impl QueryParser for Handlers {
    type Statement = Prepared;

    async fn parse_sql<C>(&self, _: &C, sql: &str, _: &[Option<Type>]) -> PgWireResult<Prepared>
    where
        C: ClientInfo + Unpin + Send + Sync,
    {
        let c = &self.connection;
        c.me()?;
        let mut all = c.server.reader.read(sql)?;
        if all.len() > 1 {
            return Err(error(
                "42601",
                "cannot insert multiple commands into a prepared statement",
            ));
        }
        let Some(s) = all.pop() else {
            return Ok(Prepared::Empty);
        };
        let limit = c.timeout(&c.me()?.role);
        tokio::time::timeout(limit, c.plan(&s))
            .await
            .map_err(|_| timed_out())?
    }

    fn get_parameter_types(&self, s: &Prepared) -> PgWireResult<Vec<Type>> {
        let Prepared::Query { parameters, .. } = s else {
            return Ok(vec![]);
        };
        let typed = parameters.iter().map(|t| match t {
            Some(t) => into_pg_type(t),
            None => Ok(Type::TEXT),
        });
        typed.collect()
    }

    fn get_result_schema(
        &self,
        s: &Prepared,
        format: Option<&Format>,
    ) -> PgWireResult<Vec<FieldInfo>> {
        match s {
            Prepared::Query { columns, .. } => {
                arrow_schema_to_pg_fields(columns, format.unwrap_or(&Format::UnifiedText), None)
            }
            Prepared::Other(Statement::Show(n)) => match self.connection.show(n)? {
                Response::Query(q) => Ok(q.row_schema().to_vec()),
                _ => Ok(vec![]),
            },
            _ => Ok(vec![]),
        }
    }
}

#[async_trait]
impl ExtendedQueryHandler for Handlers {
    type Statement = Prepared;
    type QueryParser = Handlers;

    fn query_parser(&self) -> Arc<Handlers> {
        Arc::new(self.clone())
    }

    async fn do_query<C>(
        &self,
        client: &mut C,
        portal: &Portal<Prepared>,
        _: usize,
    ) -> PgWireResult<Response>
    where
        C: ClientInfo + ClientPortalStore + Sink<PgWireBackendMessage> + Unpin + Send + Sync,
        C::PortalStore: PortalStore<Statement = Prepared>,
        C::Error: Debug,
        PgWireError: From<<C as Sink<PgWireBackendMessage>>::Error>,
    {
        let c = &self.connection;
        c.me()?;
        let (plan, columns, parameters) = match &portal.statement.statement {
            Prepared::Empty => return Ok(Response::EmptyQuery),
            Prepared::Other(s) => {
                failed(client, s)?;
                if let Statement::Deallocate(n) = s {
                    client.portal_store().rm_statement(n);
                }
                return c.other(s);
            }
            Prepared::Query {
                plan,
                columns,
                parameters,
            } => (plan, columns, parameters),
        };
        if client.transaction_status() == TransactionStatus::Error {
            failed(client, &Statement::Begin)?;
        }
        let types: Vec<Option<&DataType>> = parameters.iter().map(Option::as_ref).collect();
        let values = deserialize_parameters(portal, &types)?;
        let plan = plan.as_ref().clone();
        let plan = plan.replace_params_with_values(&values).map_err(of_query)?;
        let options = Arc::new(FormatOptions::from_client_metadata(client.metadata()));
        let turn = c.turn().await?;
        let format = &portal.result_column_format;
        c.run(plan, columns.clone(), format, options, turn).await
    }
}

impl PgWireServerHandlers for Handlers {
    fn simple_query_handler(&self) -> Arc<impl SimpleQueryHandler> {
        self.connection.clone()
    }
    fn extended_query_handler(&self) -> Arc<impl ExtendedQueryHandler> {
        Arc::new(self.clone())
    }
    fn startup_handler(&self) -> Arc<impl StartupHandler> {
        self.sign_in.clone()
    }
    fn cancel_handler(&self) -> Arc<impl CancelHandler> {
        self.connection.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use datafusion::sql::sqlparser::{dialect::PostgreSqlDialect, parser::Parser};

    /// With the check on the text out of the way, and a catalog that would take a table.
    #[tokio::test]
    async fn the_plan_alone_refuses_what_writes() {
        let ctx = SessionContext::new();
        for (sql, write) in [
            ("SELECT 1 AS x", false),
            ("EXPLAIN SELECT 1 AS x", false),
            ("COPY (SELECT 1 AS x) TO '/nowhere/x.csv'", true),
            ("SELECT 1 AS x INTO t", true),
            ("CREATE TABLE t AS SELECT 1 AS x", true),
            ("CREATE VIEW v AS SELECT 1 AS x", true),
            ("SET datafusion.execution.batch_size = 1", true),
            ("EXPLAIN CREATE TABLE t AS SELECT 1 AS x", true),
        ] {
            let ast = Parser::parse_sql(&PostgreSqlDialect {}, sql)
                .unwrap()
                .remove(0);
            let r = planned(&ctx, Box::new(ast)).await;
            assert_eq!(r.is_err(), write, "{sql}: {r:?}");
        }
    }
}
