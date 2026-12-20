//! Roles, users, and what the configuration must say before anything is served.

use anyhow::{Context, Result, bail, ensure};
use datafusion::execution::runtime_env::RuntimeEnv;
use ekos_lakehouse_engine::config::{LakeConfig, secret};
use ekos_lakehouse_engine::session::runtime;
use pgwire::api::auth::sasl::scram::{SCRAM_ITERATIONS, gen_salted_password};
use pgwire::api::auth::{AuthSource, LoginInfo, Password};
use pgwire::error::PgWireResult;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Semaphore;

/// Which schemas a role sees. The others do not exist for it: not listed, and not found by name.
#[derive(Debug, Clone)]
pub struct Schemas(Vec<String>);

impl Schemas {
    fn new(patterns: &[String]) -> Result<Schemas> {
        for p in patterns {
            let stem = p.strip_suffix('*').unwrap_or(p);
            ensure!(!p.is_empty(), "a schema has no name");
            ensure!(
                !stem.contains('*'),
                "`{p}`: `*` may only end a schema's name"
            );
        }
        Ok(Schemas(patterns.to_vec()))
    }

    pub fn allow(&self, schema: &str) -> bool {
        self.0.iter().any(|p| match p.strip_suffix('*') {
            Some(stem) => schema.starts_with(stem),
            None => p == schema,
        })
    }
}

#[derive(Debug)]
pub struct Role {
    pub name: String,
    pub schemas: Schemas,
    pub runtime: Arc<RuntimeEnv>,
    pub turns: Arc<Semaphore>,
    pub timeout: Duration,
}

struct User {
    role: Arc<Role>,
    salt: Vec<u8>,
    salted: Vec<u8>,
}

/// The users who may sign in. Their passwords are kept salted, as SCRAM needs them.
pub struct Users {
    users: BTreeMap<String, User>,
    /// Makes the answer for a name nobody has: the same salt each time, as a real user's is.
    nobody: [u8; 32],
}

impl std::fmt::Debug for Users {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.users.keys()).finish()
    }
}

impl Users {
    pub fn read(c: &LakeConfig) -> Result<Users> {
        let Some(e) = &c.endpoint else {
            bail!("lake.toml has no [endpoint]: who may sign in, and what may they read?");
        };
        ensure!(
            !e.users.is_empty(),
            "[endpoint] has no user: there is no default one, and no sign-in without a password"
        );
        let mut roles = BTreeMap::new();
        for (name, r) in &e.roles {
            ensure!(
                r.max_queries > 0 && r.query_timeout_secs > 0 && r.memory_limit_mb > 0,
                "role {name}: a limit of zero lets nothing run"
            );
            let role = Role {
                name: name.clone(),
                schemas: Schemas::new(&r.schemas).with_context(|| format!("role {name}"))?,
                runtime: runtime(c, r.memory_limit_mb)?,
                turns: Arc::new(Semaphore::new(r.max_queries)),
                timeout: Duration::from_secs(r.query_timeout_secs),
            };
            roles.insert(name.clone(), Arc::new(role));
        }
        let mut users = BTreeMap::new();
        for u in &e.users {
            let role = roles
                .get(&u.role)
                .with_context(|| format!("user {}: there is no role {}", u.name, u.role))?;
            let password = secret(&u.password_env).with_context(|| format!("user {}", u.name))?;
            let salt = rand::random::<[u8; 16]>().to_vec();
            let user = User {
                role: role.clone(),
                salted: gen_salted_password(&password, &salt, SCRAM_ITERATIONS),
                salt,
            };
            let twice = users.insert(u.name.clone(), user).is_some();
            ensure!(!twice, "user {} is there twice", u.name);
        }
        Ok(Users {
            users,
            nobody: rand::random(),
        })
    }

    /// Whether this is the user's password, for a protocol that sends it. A name nobody has takes as long.
    pub fn is(&self, user: &str, password: &str) -> bool {
        let of = |salt: &[u8]| gen_salted_password(password, salt, SCRAM_ITERATIONS);
        let Some(u) = self.users.get(user) else {
            let _ = of(&self.nobody[..16]);
            return false;
        };
        let given = of(&u.salt);
        let differ = given.iter().zip(&u.salted).fold(0, |d, (a, b)| d | (a ^ b));
        given.len() == u.salted.len() && differ == 0
    }

    pub fn role(&self, user: &str) -> Option<Arc<Role>> {
        self.users.get(user).map(|u| u.role.clone())
    }
}

#[async_trait::async_trait]
impl AuthSource for Users {
    async fn get_password(&self, login: &LoginInfo) -> PgWireResult<Password> {
        let name = login.user().unwrap_or_default();
        if let Some(u) = self.users.get(name) {
            return Ok(Password::new(Some(u.salt.clone()), u.salted.clone()));
        }
        // No such user: the exchange goes on and fails at the password, like a wrong one.
        let salt = gen_salted_password(name, &self.nobody, 1)[..16].to_vec();
        let never = rand::random::<[u8; 32]>().to_vec();
        Ok(Password::new(Some(salt), never))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_sees_the_schemas_it_names_and_no_other() {
        let s = |p: &[&str]| Schemas::new(&p.iter().map(|p| p.to_string()).collect::<Vec<_>>());
        let bi = s(&["silver_*", "gold"]).unwrap();
        assert!(bi.allow("silver_erp") && bi.allow("gold"));
        assert!(!bi.allow("bronze_erp") && !bi.allow("golden") && !bi.allow("silver"));
        assert!(s(&["*"]).unwrap().allow("bronze_erp"));
        assert!(s(&["sil*_erp"]).is_err() && s(&[""]).is_err());
    }
}
