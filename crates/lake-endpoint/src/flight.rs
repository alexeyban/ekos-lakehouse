//! Arrow Flight SQL: the same users, roles, SQL and limits as over the PostgreSQL protocol, with the rows in
//! Arrow's own form. On `arrow-flight`'s protocol layer: `datafusion-flight-sql-server` has no limits, does
//! not answer what drivers ask first, and takes Substrait plans, which no check here reads.

use crate::connection::Connection;
use crate::server::{Server, VERSION};
use arrow_flight::encode::FlightDataEncoderBuilder;
use arrow_flight::error::FlightError;
use arrow_flight::flight_service_server::{FlightService, FlightServiceServer};
use arrow_flight::sql::metadata::{SqlInfoData, SqlInfoDataBuilder};
use arrow_flight::sql::server::{FlightSqlService, PeekableFlightDataStream};
use arrow_flight::sql::{
    ActionClosePreparedStatementRequest, ActionCreatePreparedStatementRequest,
    ActionCreatePreparedStatementResult, Any, CommandGetCatalogs, CommandGetCrossReference,
    CommandGetDbSchemas, CommandGetExportedKeys, CommandGetImportedKeys, CommandGetPrimaryKeys,
    CommandGetSqlInfo, CommandGetTableTypes, CommandGetTables, CommandPreparedStatementQuery,
    CommandStatementQuery, DoPutPreparedStatementResult, ProstMessageExt, SqlInfo,
    TicketStatementQuery,
};
use arrow_flight::{
    Action, FlightDescriptor, FlightEndpoint, FlightInfo, HandshakeRequest, HandshakeResponse,
    IpcMessage, SchemaAsIpc, Ticket,
};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use datafusion::arrow::array::RecordBatch;
use datafusion::arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use datafusion::arrow::ipc::reader::StreamReader;
use datafusion::arrow::ipc::writer::{IpcWriteOptions, StreamWriter};
use datafusion::common::ParamValues;
use datafusion::logical_expr::LogicalPlan;
use datafusion::scalar::ScalarValue;
use ekos_lakehouse_engine::session::CATALOG;
use futures::{Stream, StreamExt, TryStreamExt};
use hmac::Mac;
use pgwire::error::{ErrorInfo, PgWireError};
use prost::Message;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tonic::metadata::{MetadataMap, MetadataValue};
use tonic::{Request, Response, Status, Streaming};

type Rows = <Flight as FlightService>::DoGetStream;
type Answer<T> = Result<Response<T>, Status>;

/// How long a token from a sign-in is good.
const TOKEN: Duration = Duration::from_secs(8 * 3600);

pub struct Flight {
    server: Arc<Server>,
    /// Signs the tokens. Made when the server starts: none of an earlier run is good.
    key: [u8; 32],
    info: SqlInfoData,
}

fn status(e: PgWireError) -> Status {
    let e: ErrorInfo = e.into();
    let m = format!("{} ({})", e.message, e.code);
    match e.code.as_str() {
        c if c.starts_with("28") => Status::unauthenticated(m),
        "25006" => Status::permission_denied(m),
        "57014" => Status::deadline_exceeded(m),
        c if c.starts_with("53") => Status::resource_exhausted(m),
        "42P01" => Status::not_found(m),
        "0A000" => Status::unimplemented(m),
        "58000" | "XX000" => Status::internal(m),
        _ => Status::invalid_argument(m),
    }
}

fn internal(e: impl std::fmt::Display) -> Status {
    Status::internal(e.to_string())
}

fn now() -> u64 {
    let t = SystemTime::now().duration_since(UNIX_EPOCH);
    t.unwrap_or_default().as_secs()
}

impl Flight {
    pub fn service(server: Arc<Server>) -> anyhow::Result<FlightServiceServer<Flight>> {
        let mut i = SqlInfoDataBuilder::new();
        i.append(SqlInfo::FlightSqlServerName, "EKOS lakehouse");
        i.append(SqlInfo::FlightSqlServerVersion, VERSION);
        i.append(SqlInfo::FlightSqlServerArrowVersion, "1.3");
        i.append(SqlInfo::FlightSqlServerReadOnly, true);
        i.append(SqlInfo::FlightSqlServerSql, true);
        i.append(SqlInfo::FlightSqlServerSubstrait, false);
        i.append(SqlInfo::FlightSqlServerTransaction, 0i32);
        i.append(SqlInfo::FlightSqlServerCancel, false);
        i.append(SqlInfo::SqlIdentifierQuoteChar, "\"");
        let f = Flight {
            server,
            key: rand::random(),
            info: i.build()?,
        };
        Ok(FlightServiceServer::new(f))
    }

    fn mac(&self, text: &str) -> Vec<u8> {
        let mut m = hmac::Hmac::<sha2::Sha256>::new_from_slice(&self.key)
            .unwrap_or_else(|_| unreachable!("any length is a key"));
        m.update(text.as_bytes());
        m.finalize().into_bytes().to_vec()
    }

    fn token(&self, user: &str) -> String {
        let of = format!("{}\n{user}", now() + TOKEN.as_secs());
        let m = STANDARD.encode(self.mac(&of));
        format!("{}.{m}", STANDARD.encode(of))
    }

    /// The user of a token made here, while it is good.
    fn holder(&self, token: &str) -> Option<String> {
        let (of, sign) = token.split_once('.')?;
        let of = String::from_utf8(STANDARD.decode(of).ok()?).ok()?;
        let mut m = hmac::Hmac::<sha2::Sha256>::new_from_slice(&self.key).ok()?;
        m.update(of.as_bytes());
        m.verify_slice(&STANDARD.decode(sign).ok()?).ok()?;
        let (until, user) = of.split_once('\n')?;
        (until.parse::<u64>().ok()? > now()).then(|| user.to_string())
    }

    /// Who asks: a name and password, or the token a sign-in gave.
    async fn user(&self, m: &MetadataMap) -> Result<String, Status> {
        let no = || Status::unauthenticated("not signed in");
        let given = m
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(no)?;
        let (kind, rest) = given.split_once(' ').ok_or_else(no)?;
        if kind.eq_ignore_ascii_case("bearer") {
            return self
                .holder(rest.trim())
                .ok_or_else(|| Status::unauthenticated("the token is not good any more"));
        }
        if !kind.eq_ignore_ascii_case("basic") {
            return Err(no());
        }
        // Go's driver leaves the padding out.
        let pair = STANDARD_NO_PAD
            .decode(rest.trim().trim_end_matches('='))
            .ok();
        let pair = pair
            .and_then(|p| String::from_utf8(p).ok())
            .ok_or_else(no)?;
        let (user, password) = pair.split_once(':').ok_or_else(no)?;
        let (users, u, p) = (
            self.server.users.clone(),
            user.to_string(),
            password.to_string(),
        );
        // Thousands of rounds of a hash: not on the connections' threads.
        let good = tokio::task::spawn_blocking(move || users.is(&u, &p)).await;
        if good.unwrap_or(false) {
            return Ok(user.into());
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        tracing::warn!("a Flight sign-in failed");
        Err(Status::unauthenticated("the name or the password is wrong"))
    }

    async fn connection<T>(&self, r: &Request<T>) -> Result<Connection, Status> {
        let user = self.user(r.metadata()).await?;
        Connection::of(self.server.clone(), &user).map_err(status)
    }

    /// The answer to "what is this": its columns, and the ticket that gets it.
    fn info(
        &self,
        schema: &Schema,
        ticket: impl ProstMessageExt,
        r: Request<FlightDescriptor>,
    ) -> Answer<FlightInfo> {
        let t = Ticket::new(ticket.as_any().encode_to_vec());
        let i = FlightInfo::new()
            .try_with_schema(schema)
            .map_err(internal)?
            .with_endpoint(FlightEndpoint::new().with_ticket(t))
            .with_descriptor(r.into_inner());
        Ok(Response::new(i))
    }

    async fn rows(&self, c: Connection, plan: LogicalPlan, columns: SchemaRef) -> Answer<Rows> {
        let rows = c.batches(plan, columns.clone()).await.map_err(status)?;
        // The connection goes with its rows: when it ends, so does its query.
        let rows = rows.map(move |b| {
            let _ = &c;
            b.map_err(|e| FlightError::Tonic(Box::new(status(e))))
        });
        Ok(sent(columns, rows))
    }
}

fn sent(
    schema: SchemaRef,
    rows: impl Stream<Item = Result<RecordBatch, FlightError>> + Send + 'static,
) -> Response<Rows> {
    let s = FlightDataEncoderBuilder::new()
        .with_schema(schema)
        .build(rows);
    let s = s.map_err(|e| match e {
        FlightError::Tonic(s) => *s,
        e => internal(e),
    });
    Response::new(s.boxed())
}

fn one(b: Result<RecordBatch, impl std::fmt::Display>) -> Answer<Rows> {
    let b = b.map_err(internal)?;
    Ok(sent(b.schema(), futures::stream::iter([Ok(b)])))
}

/// A prepared statement's handle is the statement and its parameters: the server keeps nothing.
struct Handle {
    sql: String,
    /// One row, as an Arrow stream; empty when none were given.
    parameters: Vec<u8>,
}

impl Handle {
    fn write(&self) -> Vec<u8> {
        let mut out = (self.sql.len() as u64).to_be_bytes().to_vec();
        out.extend(self.sql.as_bytes());
        out.extend(&self.parameters);
        out
    }

    fn read(b: &[u8]) -> Result<Handle, Status> {
        let read = || {
            let (n, rest) = b.split_first_chunk::<8>()?;
            let n = usize::try_from(u64::from_be_bytes(*n)).ok()?;
            let (sql, p) = rest.split_at_checked(n)?;
            Some(Handle {
                sql: String::from_utf8(sql.to_vec()).ok()?,
                parameters: p.to_vec(),
            })
        };
        read().ok_or_else(|| Status::invalid_argument("not a statement's handle"))
    }

    fn values(&self) -> Result<Option<ParamValues>, Status> {
        if self.parameters.is_empty() {
            return Ok(None);
        }
        let bad = |e: &dyn std::fmt::Display| Status::invalid_argument(format!("parameters: {e}"));
        let mut r = StreamReader::try_new(self.parameters.as_slice(), None).map_err(|e| bad(&e))?;
        let Some(b) = r.next() else {
            return Ok(None);
        };
        let b = b.map_err(|e| bad(&e))?;
        if b.num_rows() != 1 || r.next().is_some() {
            return Err(Status::invalid_argument("one row of parameters at a time"));
        }
        let v: Result<Vec<ScalarValue>, _> = b
            .columns()
            .iter()
            .map(|c| ScalarValue::try_from_array(c, 0))
            .collect();
        Ok(Some(ParamValues::from(v.map_err(|e| bad(&e))?)))
    }
}

/// `?` as `$1`, `$2`, …: the JDBC driver sends a statement as it was written. A `?` in a string, a quoted
/// name or a comment is text.
fn numbered(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len() + 8);
    let mut rest = sql;
    let mut n = 0;
    while let Some(c) = rest.chars().next() {
        let end = match c {
            '\'' | '"' => rest[1..].find(c).map(|i| i + 2),
            '-' if rest.starts_with("--") => rest.find('\n'),
            '/' if rest.starts_with("/*") => rest.find("*/").map(|i| i + 2),
            '?' => {
                n += 1;
                out.push_str(&format!("${n}"));
                rest = &rest[1..];
                continue;
            }
            c => Some(c.len_utf8()),
        };
        let (piece, next) = rest.split_at(end.unwrap_or(rest.len()));
        out.push_str(piece);
        rest = next;
    }
    out
}

fn key_columns(foreign: bool) -> SchemaRef {
    let text = |n: &str, null| Field::new(n, DataType::Utf8, null);
    Arc::new(Schema::new(if foreign {
        let mut f = vec![];
        for side in ["pk", "fk"] {
            f.push(text(&format!("{side}_catalog_name"), true));
            f.push(text(&format!("{side}_db_schema_name"), true));
            f.push(text(&format!("{side}_table_name"), false));
            f.push(text(&format!("{side}_column_name"), false));
        }
        f.push(Field::new("key_sequence", DataType::Int32, false));
        f.push(text("fk_key_name", true));
        f.push(text("pk_key_name", true));
        f.push(Field::new("update_rule", DataType::UInt8, false));
        f.push(Field::new("delete_rule", DataType::UInt8, false));
        f
    } else {
        vec![
            text("catalog_name", true),
            text("db_schema_name", true),
            text("table_name", false),
            text("column_name", false),
            Field::new("key_sequence", DataType::Int32, false),
            text("key_name", true),
        ]
    }))
}

fn no_keys(foreign: bool) -> Answer<Rows> {
    one(Ok::<_, Status>(RecordBatch::new_empty(key_columns(
        foreign,
    ))))
}

#[tonic::async_trait]
impl FlightSqlService for Flight {
    type FlightService = Flight;

    async fn do_handshake(
        &self,
        r: Request<Streaming<HandshakeRequest>>,
    ) -> Answer<Pin<Box<dyn Stream<Item = Result<HandshakeResponse, Status>> + Send>>> {
        let token = self.token(&self.user(r.metadata()).await?);
        let said = HandshakeResponse {
            protocol_version: 0,
            payload: token.clone().into(),
        };
        let mut out: Response<Pin<Box<dyn Stream<Item = _> + Send>>> =
            Response::new(Box::pin(futures::stream::iter([Ok(said)])));
        let v = MetadataValue::try_from(format!("Bearer {token}")).map_err(internal)?;
        out.metadata_mut().insert("authorization", v);
        Ok(out)
    }

    async fn get_flight_info_statement(
        &self,
        q: CommandStatementQuery,
        r: Request<FlightDescriptor>,
    ) -> Answer<FlightInfo> {
        let c = self.connection(&r).await?;
        let (_, columns, _) = c.query(&q.query).await.map_err(status)?;
        let t = TicketStatementQuery {
            statement_handle: q.query.into(),
        };
        self.info(&columns, t, r)
    }

    async fn do_get_statement(&self, t: TicketStatementQuery, r: Request<Ticket>) -> Answer<Rows> {
        let c = self.connection(&r).await?;
        let sql = String::from_utf8(t.statement_handle.to_vec())
            .map_err(|_| Status::invalid_argument("not a ticket of this server"))?;
        let (plan, columns, _) = c.query(&sql).await.map_err(status)?;
        self.rows(c, Arc::unwrap_or_clone(plan), columns).await
    }

    async fn do_action_create_prepared_statement(
        &self,
        q: ActionCreatePreparedStatementRequest,
        r: Request<Action>,
    ) -> Result<ActionCreatePreparedStatementResult, Status> {
        let c = self.connection(&r).await?;
        let sql = numbered(&q.query);
        let (_, columns, parameters) = c.query(&sql).await.map_err(status)?;
        let p: Vec<Field> = (1..)
            .zip(parameters)
            .map(|(i, t)| Field::new(format!("${i}"), t.unwrap_or(DataType::Null), true))
            .collect();
        let o = IpcWriteOptions::default();
        let ipc = |s: &Schema| -> Result<IpcMessage, Status> {
            SchemaAsIpc::new(s, &o)
                .try_into()
                .map_err(|e: datafusion::arrow::error::ArrowError| internal(e))
        };
        let h = Handle {
            sql,
            parameters: vec![],
        };
        Ok(ActionCreatePreparedStatementResult {
            prepared_statement_handle: h.write().into(),
            dataset_schema: ipc(&columns)?.0,
            parameter_schema: ipc(&Schema::new(p))?.0,
        })
    }

    async fn do_action_close_prepared_statement(
        &self,
        _: ActionClosePreparedStatementRequest,
        r: Request<Action>,
    ) -> Result<(), Status> {
        self.user(r.metadata()).await?;
        Ok(())
    }

    async fn do_put_prepared_statement_query(
        &self,
        q: CommandPreparedStatementQuery,
        r: Request<PeekableFlightDataStream>,
    ) -> Result<DoPutPreparedStatementResult, Status> {
        self.user(r.metadata()).await?;
        let mut h = Handle::read(&q.prepared_statement_handle)?;
        let data = r.into_inner().map_err(|e| FlightError::Tonic(Box::new(e)));
        let rows = arrow_flight::decode::FlightRecordBatchStream::new_from_flight_data(data);
        let rows: Vec<RecordBatch> = rows
            .try_collect()
            .await
            .map_err(|e| Status::invalid_argument(e.to_string()))?;
        h.parameters.clear();
        if let Some(b) = rows.iter().find(|b| b.num_rows() > 0) {
            let mut w = StreamWriter::try_new(&mut h.parameters, &b.schema()).map_err(internal)?;
            for b in &rows {
                w.write(b).map_err(internal)?;
            }
            w.finish().map_err(internal)?;
        }
        h.values()?;
        Ok(DoPutPreparedStatementResult {
            prepared_statement_handle: Some(h.write().into()),
        })
    }

    async fn get_flight_info_prepared_statement(
        &self,
        q: CommandPreparedStatementQuery,
        r: Request<FlightDescriptor>,
    ) -> Answer<FlightInfo> {
        let c = self.connection(&r).await?;
        let h = Handle::read(&q.prepared_statement_handle)?;
        let (_, columns, _) = c.query(&h.sql).await.map_err(status)?;
        self.info(&columns, q, r)
    }

    async fn do_get_prepared_statement(
        &self,
        q: CommandPreparedStatementQuery,
        r: Request<Ticket>,
    ) -> Answer<Rows> {
        let c = self.connection(&r).await?;
        let h = Handle::read(&q.prepared_statement_handle)?;
        let (plan, columns, parameters) = c.query(&h.sql).await.map_err(status)?;
        let mut plan = Arc::unwrap_or_clone(plan);
        match h.values()? {
            Some(v) => {
                let v = plan.replace_params_with_values(&v);
                plan = v.map_err(|e| Status::invalid_argument(e.strip_backtrace()))?;
            }
            None if !parameters.is_empty() => {
                return Err(Status::invalid_argument(format!(
                    "the statement has {} parameter(s), and none was given",
                    parameters.len()
                )));
            }
            None => {}
        }
        self.rows(c, plan, columns).await
    }

    async fn get_flight_info_catalogs(
        &self,
        q: CommandGetCatalogs,
        r: Request<FlightDescriptor>,
    ) -> Answer<FlightInfo> {
        self.user(r.metadata()).await?;
        let s = q.into_builder().schema();
        self.info(&s, q, r)
    }

    async fn do_get_catalogs(&self, q: CommandGetCatalogs, r: Request<Ticket>) -> Answer<Rows> {
        self.user(r.metadata()).await?;
        let mut b = q.into_builder();
        b.append(CATALOG);
        one(b.build())
    }

    async fn get_flight_info_schemas(
        &self,
        q: CommandGetDbSchemas,
        r: Request<FlightDescriptor>,
    ) -> Answer<FlightInfo> {
        self.user(r.metadata()).await?;
        let s = q.clone().into_builder().schema();
        self.info(&s, q, r)
    }

    async fn do_get_schemas(&self, q: CommandGetDbSchemas, r: Request<Ticket>) -> Answer<Rows> {
        let user = self.user(r.metadata()).await?;
        let mut b = q.into_builder();
        for ns in self.server.seen_by(&user).into_keys() {
            b.append(CATALOG, ns);
        }
        one(b.build())
    }

    async fn get_flight_info_tables(
        &self,
        q: CommandGetTables,
        r: Request<FlightDescriptor>,
    ) -> Answer<FlightInfo> {
        self.user(r.metadata()).await?;
        let s = q.clone().into_builder().schema();
        self.info(&s, q, r)
    }

    async fn do_get_tables(&self, q: CommandGetTables, r: Request<Ticket>) -> Answer<Rows> {
        let user = self.user(r.metadata()).await?;
        let mut b = q.into_builder();
        for (ns, s) in self.server.seen_by(&user) {
            for (name, t) in s.tables {
                b.append(CATALOG, &ns, name, "TABLE", &t.columns)
                    .map_err(internal)?;
            }
        }
        one(b.build())
    }

    async fn get_flight_info_table_types(
        &self,
        q: CommandGetTableTypes,
        r: Request<FlightDescriptor>,
    ) -> Answer<FlightInfo> {
        self.user(r.metadata()).await?;
        let s = q.into_builder().schema();
        self.info(&s, q, r)
    }

    async fn do_get_table_types(
        &self,
        q: CommandGetTableTypes,
        r: Request<Ticket>,
    ) -> Answer<Rows> {
        self.user(r.metadata()).await?;
        let mut b = q.into_builder();
        b.append("TABLE");
        one(b.build())
    }

    async fn get_flight_info_sql_info(
        &self,
        q: CommandGetSqlInfo,
        r: Request<FlightDescriptor>,
    ) -> Answer<FlightInfo> {
        self.user(r.metadata()).await?;
        let s = q.clone().into_builder(&self.info).schema();
        self.info(&s, q, r)
    }

    async fn do_get_sql_info(&self, q: CommandGetSqlInfo, r: Request<Ticket>) -> Answer<Rows> {
        self.user(r.metadata()).await?;
        one(q.into_builder(&self.info).build())
    }

    // The lakehouse declares no key.
    async fn get_flight_info_primary_keys(
        &self,
        q: CommandGetPrimaryKeys,
        r: Request<FlightDescriptor>,
    ) -> Answer<FlightInfo> {
        self.user(r.metadata()).await?;
        self.info(&key_columns(false), q, r)
    }
    async fn do_get_primary_keys(
        &self,
        _: CommandGetPrimaryKeys,
        r: Request<Ticket>,
    ) -> Answer<Rows> {
        self.user(r.metadata()).await?;
        no_keys(false)
    }
    async fn get_flight_info_exported_keys(
        &self,
        q: CommandGetExportedKeys,
        r: Request<FlightDescriptor>,
    ) -> Answer<FlightInfo> {
        self.user(r.metadata()).await?;
        self.info(&key_columns(true), q, r)
    }
    async fn do_get_exported_keys(
        &self,
        _: CommandGetExportedKeys,
        r: Request<Ticket>,
    ) -> Answer<Rows> {
        self.user(r.metadata()).await?;
        no_keys(true)
    }
    async fn get_flight_info_imported_keys(
        &self,
        q: CommandGetImportedKeys,
        r: Request<FlightDescriptor>,
    ) -> Answer<FlightInfo> {
        self.user(r.metadata()).await?;
        self.info(&key_columns(true), q, r)
    }
    async fn do_get_imported_keys(
        &self,
        _: CommandGetImportedKeys,
        r: Request<Ticket>,
    ) -> Answer<Rows> {
        self.user(r.metadata()).await?;
        no_keys(true)
    }
    async fn get_flight_info_cross_reference(
        &self,
        q: CommandGetCrossReference,
        r: Request<FlightDescriptor>,
    ) -> Answer<FlightInfo> {
        self.user(r.metadata()).await?;
        self.info(&key_columns(true), q, r)
    }
    async fn do_get_cross_reference(
        &self,
        _: CommandGetCrossReference,
        r: Request<Ticket>,
    ) -> Answer<Rows> {
        self.user(r.metadata()).await?;
        no_keys(true)
    }

    // Everything else the protocol has (updates, ingestion, Substrait, transactions) is refused by the
    // trait's own answers: `unimplemented`.

    async fn do_get_fallback(&self, r: Request<Ticket>, _: Any) -> Answer<Rows> {
        self.user(r.metadata()).await?;
        Err(Status::unimplemented("this is not something to get here"))
    }

    async fn register_sql_info(&self, _: i32, _: &SqlInfo) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_parameter_is_numbered() {
        for (sql, want) in [
            ("SELECT ? + ?", "SELECT $1 + $2"),
            (
                "SELECT 'a?b''?', \"c?\" -- ?\n, ? /* ? */",
                "SELECT 'a?b''?', \"c?\" -- ?\n, $1 /* ? */",
            ),
            ("SELECT 'open ?", "SELECT 'open ?"),
            ("SELECT 'żółć' WHERE a = ?", "SELECT 'żółć' WHERE a = $1"),
        ] {
            assert_eq!(numbered(sql), want);
        }
    }
}
