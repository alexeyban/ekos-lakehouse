//! Jinja as the generated projects use it. A function that is not here is an error with its name.

use anyhow::{Result, anyhow};
use minijinja::value::{Kwargs, Rest, Value as Jinja};
use minijinja::{AutoEscape, Environment, Error, ErrorKind, UndefinedBehavior, context};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

/// What a rendering may ask for, and what it was found to use.
#[derive(Default)]
pub struct Scope {
    pub vars: Map<String, Value>,
    /// `ref` name → relation. `None` while the project is read: every name is taken, and kept.
    pub refs: Option<BTreeMap<String, String>>,
    pub sources: Option<BTreeMap<(String, String), String>>,
    pub this: String,
    pub incremental: bool,
    /// An unset `env_var` without a default renders as `<env:NAME>` instead of failing: for reading a project's
    /// structure (its models and edges), which no secret changes.
    pub placeholder_env: bool,
}

#[derive(Debug, Default, Clone)]
pub struct Used {
    pub config: Map<String, Value>,
    pub refs: Vec<String>,
    pub sources: Vec<(String, String)>,
}

fn bad(m: impl Into<String>) -> Error {
    Error::new(ErrorKind::InvalidOperation, m.into())
}

fn env_var(name: &str, default: Option<String>, placeholder: bool) -> Result<String, Error> {
    match std::env::var(name).ok().or(default) {
        Some(v) => Ok(v),
        None if placeholder => Ok(format!("<env:{name}>")),
        None => Err(bad(format!("the environment variable {name} is not set"))),
    }
}

/// Text of a project file that may name the environment. With `placeholder`, an unset variable is `<env:NAME>`.
pub fn of_environment(text: &str, placeholder: bool) -> Result<String> {
    let mut e = Environment::new();
    e.set_undefined_behavior(UndefinedBehavior::Strict);
    e.add_function("env_var", move |n: String, d: Option<String>| {
        env_var(&n, d, placeholder)
    });
    Ok(e.render_str(text, ())?)
}

pub fn render(text: &str, scope: Scope) -> Result<(String, Used)> {
    let used: Arc<Mutex<Used>> = Arc::default();
    let scope = Arc::new(scope);
    let mut e = Environment::new();
    e.set_undefined_behavior(UndefinedBehavior::Strict);
    e.set_auto_escape_callback(|_| AutoEscape::None);
    e.set_keep_trailing_newline(true);
    let lock = |u: &Arc<Mutex<Used>>| u.clone();

    let u = lock(&used);
    e.add_function("config", move |kw: Kwargs| -> Result<String, Error> {
        let mut u = u.lock().unwrap_or_else(PoisonError::into_inner);
        for k in kw.args() {
            let v: Jinja = kw.get(k)?;
            let v = serde_json::to_value(&v).map_err(|e| bad(e.to_string()))?;
            u.config.insert(k.to_string(), v);
        }
        Ok(String::new())
    });
    let (u, s) = (lock(&used), scope.clone());
    e.add_function("ref", move |names: Rest<String>| -> Result<String, Error> {
        let [name] = names.0.as_slice() else {
            return Err(bad("ref() with a package is not supported"));
        };
        let mut u = u.lock().unwrap_or_else(PoisonError::into_inner);
        if !u.refs.contains(name) {
            u.refs.push(name.clone());
        }
        match &s.refs {
            None => Ok(name.clone()),
            Some(r) => r
                .get(name)
                .cloned()
                .ok_or_else(|| bad(format!("ref('{name}'): the project has no such model"))),
        }
    });
    let (u, s) = (lock(&used), scope.clone());
    e.add_function(
        "source",
        move |a: String, b: String| -> Result<String, Error> {
            let key = (a, b);
            let mut u = u.lock().unwrap_or_else(PoisonError::into_inner);
            if !u.sources.contains(&key) {
                u.sources.push(key.clone());
            }
            match &s.sources {
                None => Ok(format!("{}.{}", key.0, key.1)),
                Some(r) => r.get(&key).cloned().ok_or_else(|| {
                    bad(format!("source('{}', '{}') is not declared", key.0, key.1))
                }),
            }
        },
    );
    let s = scope.clone();
    let var = move |n: &str, d: Option<Jinja>| -> Result<Jinja, Error> {
        match (s.vars.get(n), d) {
            (Some(v), _) => Ok(Jinja::from_serialize(v)),
            (None, Some(d)) => Ok(d),
            (None, None) => Err(bad(format!("the variable `{n}` is not set"))),
        }
    };
    let of = var.clone();
    e.add_function("var", move |n: String, d: Option<Jinja>| of(&n, d));
    // The macro of EKOS RFC 0285, whose text in the project was compared with ours.
    e.add_function(
        "ekos_var",
        move |n: String, kind: String, d: Option<Jinja>| -> Result<String, Error> {
            let v = var(&n, Some(d.unwrap_or(Jinja::from(()))))?;
            let v = (!v.is_none()).then(|| v.to_string());
            ekos_lakehouse_etl_expr::var::render_value(&n, &kind, v.as_deref()).map_err(bad)
        },
    );
    let placeholder = scope.placeholder_env;
    e.add_function("env_var", move |n: String, d: Option<String>| {
        env_var(&n, d, placeholder)
    });
    let inc = scope.incremental;
    e.add_function("is_incremental", move || inc);
    let text = e
        .render_str(text, context! { this => scope.this.clone(), none => () })
        .map_err(|e| {
            let at = e.line().map_or(String::new(), |l| format!(" (line {l})"));
            let what = e.detail().map_or(e.kind().to_string(), str::to_string);
            anyhow!("{what}{at}")
        })?;
    let used = used.lock().unwrap_or_else(PoisonError::into_inner).clone();
    Ok((text, used))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_model_uses_is_found_and_what_is_unknown_is_named() {
        let read = |t: &str| render(t, Scope::default());
        let (text, u) = read(
            "{{ config(materialized='table', unique_key=['a', 'b'], alias='x\\'y') }}\n\
             select * from {{ source('s', 't') }} join {{ ref('m') }} join {{ ref('m') }}\n",
        )
        .unwrap();
        assert_eq!(text, "\nselect * from s.t join m join m\n");
        assert_eq!(u.refs, ["m"]);
        assert_eq!(u.sources, [("s".to_string(), "t".to_string())]);
        assert_eq!(u.config["unique_key"], serde_json::json!(["a", "b"]));
        assert_eq!(u.config["alias"], "x'y");
        for (t, what) in [
            ("{{ dbt_utils.star(a) }}", "undefined"),
            ("{{ my_macro() }}", "my_macro"),
            ("{{ var('k') }}", "`k` is not set"),
            ("{{ ref('p', 'm') }}", "package"),
        ] {
            let e = read(t).unwrap_err().to_string();
            assert!(e.contains(what), "{t}: {e}");
        }
    }

    #[test]
    fn a_variable_never_becomes_sql() {
        let go = |v: Value, t: &str| {
            let scope = Scope {
                vars: Map::from_iter([("v".to_string(), v)]),
                ..Default::default()
            };
            render(t, scope).map(|r| r.0)
        };
        let t = "{{ ekos_var('v', 'text', none) }}";
        assert_eq!(go("a'; drop".into(), t).unwrap(), "'a''; drop'");
        assert_eq!(go(Value::Null, t).unwrap(), "NULL");
        assert!(go("1; x".into(), "{{ ekos_var('v', 'integer') }}").is_err());
    }
}
