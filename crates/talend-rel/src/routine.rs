//! Custom routines whose body the lowering recognises (EKOS RFC 0267 phase 2 §Custom routines).
//!
//! A routine is project Java code; the lowering does not interpret Java bodies. It recognises one
//! shape, found in every custom routine of the fixtures: a digest of the method's one `String`
//! parameter, written as two hex digits per byte. Anything else stays a gap naming the routine.

use ekos_lakehouse_etl_expr::Func;
use ekos_lakehouse_etl_expr::java::JExpr;
use ekos_lakehouse_etl_expr::stmt::Stmt;
use ekos_talend::Routine;

/// A recognised digest routine method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Digest {
    pub func: Func,
    /// `String.format("%02X")`: the hex is upper case.
    pub upper: bool,
    /// The body returns null for a null input; otherwise a null stops the job.
    pub null_safe: bool,
    /// `getBytes("UTF-8")` / `StandardCharsets.UTF_8`; otherwise the platform's charset.
    pub utf8: bool,
}

/// The method `class.method` of a custom routine, when its body is a digest.
pub fn digest(routines: &[Routine], class: &str, method: &str) -> Option<Digest> {
    let r = routines.iter().find(|r| !r.system && r.name == class)?;
    let source = r.source.as_deref()?;
    let (param, body) = method_body(source, method)?;
    let compact: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    let func = ["MD5", "SHA-1", "SHA1", "SHA-256", "SHA256"]
        .into_iter()
        .find(|a| compact.contains(&format!("MessageDigest.getInstance(\"{a}\")")))
        .map(|a| match a {
            "MD5" => Func::Md5Hex,
            "SHA-1" | "SHA1" => Func::Sha1Hex,
            _ => Func::Sha256Hex,
        })?;
    if compact.matches("MessageDigest.getInstance(").count() != 1
        || !compact.contains(&format!(".digest({param}.getBytes("))
    {
        return None;
    }
    // Two hex digits per byte, zero-padded.
    let upper = if compact.contains("String.format(\"%02X\"") {
        true
    } else if compact.contains("String.format(\"%02x\"")
        || (compact.contains("Integer.toHexString(")
            && (compact.contains("|0x100).substring(1,3)") || compact.contains(".length()==1)")))
    {
        false
    } else {
        return None;
    };
    let null_safe = compact.contains(&format!("if({param}==null)returnnull"))
        || compact.contains(&format!("if({param}==null){{returnnull"));
    let utf8 = compact.contains("getBytes(\"UTF-8\")")
        || compact.contains("getBytes(StandardCharsets.UTF_8)")
        || compact.contains("getBytes(java.nio.charset.StandardCharsets.UTF_8)");
    Some(Digest {
        func,
        upper,
        null_safe,
        utf8,
    })
}

/// `public static String <method>(String <p>) { … }`: the parameter's name and the body.
fn method_body<'a>(source: &'a str, method: &str) -> Option<(String, &'a str)> {
    let mut from = 0;
    while let Some(at) = source[from..].find(method) {
        let start = from + at;
        from = start + method.len();
        let before = source[..start].trim_end();
        if !before.ends_with("String") || !source[..start].contains("static") {
            continue;
        }
        let rest = &source[start + method.len()..];
        let rest_trim = rest.trim_start();
        let Some(params) = rest_trim.strip_prefix('(') else {
            continue;
        };
        let close = params.find(')')?;
        let p: Vec<&str> = params[..close].split_whitespace().collect();
        let [ty, name] = p.as_slice() else {
            return None;
        };
        if *ty != "String" && *ty != "java.lang.String" {
            return None;
        }
        let after = &params[close + 1..];
        let open = after.find('{')?;
        let body = &after[open..];
        let mut depth = 0usize;
        for (i, ch) in body.char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(((*name).to_string(), &body[1..i]));
                    }
                }
                _ => {}
            }
        }
        return None;
    }
    None
}

/// The synthetic class the inliner's own operations are called on (`#` is not a Java identifier
/// character, so no project class can have the name). [`crate::expr`] lowers them.
pub const INLINE: &str = "#ekos";

/// A custom routine's public static method, as declared.
#[derive(Debug, Clone, PartialEq)]
pub struct Method {
    pub name: String,
    /// The declared return type, as written (`Date`, `String`, `Geometry`).
    pub returns: String,
    /// `(type, name)` in order.
    pub params: Vec<(String, String)>,
    pub body: String,
}

/// An inlined routine call: the expression it stands for, written over the caller's own
/// expressions and the [`INLINE`] operations, and the notes the lowering must carry.
#[derive(Debug, Clone, PartialEq)]
pub struct Inlined {
    pub expr: JExpr,
    pub notes: Vec<String>,
}

/// The public static methods of a routine's source: comments removed, bodies by brace matching
/// that skips string and character literals.
pub fn methods(source: &str) -> Vec<Method> {
    let src = strip_comments(source);
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = src[from..].find("static") {
        let start = from + at;
        from = start + "static".len();
        let head_end = match src[from..].find(['{', ';', '=']) {
            Some(e) => from + e,
            None => break,
        };
        if !src[from..head_end].contains('(') || src.as_bytes().get(head_end) != Some(&b'{') {
            continue;
        }
        let head = &src[from..head_end];
        let open = head.find('(').unwrap_or_default();
        let close = head.rfind(')').unwrap_or_default();
        let before: Vec<&str> = head[..open].split_whitespace().collect();
        let Some(name) = before.last() else { continue };
        let params: Vec<(String, String)> = head[open + 1..close]
            .split(',')
            .filter(|p| !p.trim().is_empty())
            .filter_map(|p| {
                let w: Vec<&str> = p.split_whitespace().filter(|w| *w != "final").collect();
                match w.as_slice() {
                    [.., ty, n] => Some(((*ty).to_string(), (*n).to_string())),
                    _ => None,
                }
            })
            .collect();
        let Some(end) = matching_brace(&src, head_end) else {
            break;
        };
        out.push(Method {
            returns: before
                .len()
                .checked_sub(2)
                .and_then(|i| before.get(i))
                .map(|t| (*t).to_string())
                .unwrap_or_default(),
            name: (*name).to_string(),
            params,
            body: src[head_end + 1..end].to_string(),
        });
        from = end;
    }
    out
}

fn strip_comments(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                    i += 1;
                }
                i += 2;
                out.push(' ');
            }
            q @ (b'"' | b'\'') => {
                let start = i;
                i += 1;
                while i < b.len() && b[i] != q {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i += 1;
                out.push_str(&s[start..i.min(s.len())]);
            }
            _ => {
                let ch = s[i..].chars().next().unwrap_or(' ');
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    out
}

/// The index of the `}` closing the `{` at `open`, string and character literals skipped.
fn matching_brace(s: &str, open: usize) -> Option<usize> {
    let b = s.as_bytes();
    let mut depth = 0usize;
    let mut i = open;
    while i < b.len() {
        match b[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            q @ (b'"' | b'\'') => {
                i += 1;
                while i < b.len() && b[i] != q {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// `try { X } catch (E e) { throw new RuntimeException(e); }` → `X`: both engines stop the run on
/// the failure, so the wrapper changes nothing. Any other body is returned as it is.
fn without_rethrow(body: &str) -> &str {
    let t = body.trim();
    let Some(rest) = t.strip_prefix("try") else {
        return body;
    };
    let Some(open) = rest.find('{') else {
        return body;
    };
    if !rest[..open].trim().is_empty() {
        return body;
    }
    let Some(close) = matching_brace(rest, open) else {
        return body;
    };
    let tail = rest[close + 1..].trim_start();
    let rethrows = tail.strip_prefix("catch").is_some_and(|t| {
        let t = t.trim_start();
        let (Some(o), Some(p)) = (t.find('('), t.find(')')) else {
            return false;
        };
        let var = t[o + 1..p].split_whitespace().last().unwrap_or("");
        let after: String = t[p + 1..].chars().filter(|c| !c.is_whitespace()).collect();
        !var.is_empty() && after == format!("{{thrownewRuntimeException({var});}}")
    });
    if rethrows {
        &rest[open + 1..close]
    } else {
        body
    }
}

/// What the type of an argument says about which overload it fits: `None` when not known.
fn kind_of(e: &JExpr) -> Option<&'static str> {
    match e {
        JExpr::Str(_) => Some("String"),
        JExpr::Bool(_) => Some("boolean"),
        JExpr::Int(_) => Some("int"),
        JExpr::Float(_) => Some("double"),
        JExpr::Call(Some(r), m, _)
            if m == "parseDate" && matches!(r.as_ref(), JExpr::Name(n) if n == "TalendDate") =>
        {
            Some("Date")
        }
        JExpr::Call(Some(r), m, _)
            if is_inline(r) && (m == "trunc" || m == "addMillis" || m == "roundSecond") =>
        {
            Some("Date")
        }
        _ => None,
    }
}

fn fits(param_type: &str, arg: Option<&'static str>) -> bool {
    let Some(a) = arg else { return true };
    match a {
        "String" => param_type == "String",
        "boolean" => matches!(param_type, "boolean" | "Boolean"),
        "int" => matches!(
            param_type,
            "int" | "long" | "Integer" | "Long" | "short" | "double" | "float" | "Double" | "Float"
        ),
        "double" => matches!(param_type, "double" | "float" | "Double" | "Float"),
        "Date" => matches!(param_type, "Date" | "java.util.Date"),
        _ => true,
    }
}

fn is_inline(e: &JExpr) -> bool {
    matches!(e, JExpr::Field(r, c) if c == INLINE && matches!(r.as_ref(), JExpr::Name(n) if n == "routines"))
}

fn inline_call(op: &str, args: Vec<JExpr>) -> JExpr {
    JExpr::Call(
        Some(Box::new(JExpr::Field(
            Box::new(JExpr::Name("routines".into())),
            INLINE.into(),
        ))),
        op.into(),
        args,
    )
}

/// Inlines the call `class.name(args)` of a custom routine (EKOS RFC 0283 C4). The body must be
/// guards, locals and one `return`, optionally in a rethrowing `try`; `Calendar` truncation,
/// `FastDateParser` parsing and `Date` millisecond arithmetic are recognised. `Err` names the
/// first thing outside that, or that no method fits.
pub fn inline(
    routines: &[Routine],
    class: &str,
    name: &str,
    args: &[JExpr],
) -> Result<Inlined, String> {
    let r = routines
        .iter()
        .find(|r| !r.system && r.name == class)
        .ok_or_else(|| format!("routine `{class}` is not in the project"))?;
    let source = r
        .source
        .as_deref()
        .ok_or_else(|| format!("routine `{class}` has no source"))?;
    let all = methods(source);
    let fitting: Vec<&Method> = all
        .iter()
        .filter(|m| m.name == name && m.params.len() == args.len())
        .filter(|m| {
            m.params
                .iter()
                .zip(args)
                .all(|((t, _), a)| fits(t, kind_of(a)))
        })
        .collect();
    let m = match fitting.as_slice() {
        [m] => *m,
        [] => {
            return Err(format!(
                "routine `{class}.{name}` with {} argument(s) is not in the project",
                args.len()
            ));
        }
        _ => {
            return Err(format!(
                "routine `{class}.{name}` has {} overloads with {} argument(s); the arguments' types decide, which the lowering does not know",
                fitting.len(),
                args.len()
            ));
        }
    };
    const SCALARS: &[&str] = &[
        "String",
        "Date",
        "java.util.Date",
        "int",
        "long",
        "double",
        "float",
        "short",
        "boolean",
        "Integer",
        "Long",
        "Double",
        "Float",
        "Short",
        "Boolean",
        "BigDecimal",
        "char",
        "Character",
    ];
    if !SCALARS.contains(&m.returns.as_str()) {
        return Err(format!(
            "it returns a `{}`, which the lakehouse has no type for",
            m.returns
        ));
    }
    let stmts = ekos_lakehouse_etl_expr::stmt::parse_script(without_rethrow(&m.body), false)
        .map_err(|g| format!("its body does not parse: {}", g.reason))?;
    let mut run = Run {
        class,
        env: m
            .params
            .iter()
            .zip(args)
            .map(|((_, n), a)| (n.clone(), a.clone()))
            .collect(),
        notes: Vec::new(),
    };
    let expr = run
        .block(&stmts)?
        .ok_or_else(|| "its body does not return a value".to_string())?;
    run.notes.insert(
        0,
        format!("routine `{class}.{name}` is inlined from its source: read the original"),
    );
    Ok(Inlined {
        expr,
        notes: run.notes,
    })
}

/// Symbolic execution of a routine body: every name stands for an expression of the caller's.
struct Run<'a> {
    class: &'a str,
    env: std::collections::HashMap<String, JExpr>,
    notes: Vec<String>,
}

impl Run<'_> {
    /// Runs statements; `Some` when they return.
    fn block(&mut self, stmts: &[Stmt]) -> Result<Option<JExpr>, String> {
        for (i, st) in stmts.iter().enumerate() {
            match st {
                Stmt::Block(b) => {
                    if let Some(v) = self.block(b)? {
                        return Ok(Some(v));
                    }
                }
                Stmt::Decl(ds) => {
                    for (n, init) in ds {
                        let v = match init {
                            Some(e) => self.value(e)?,
                            None => JExpr::Null,
                        };
                        self.env.insert(n.clone(), v);
                    }
                }
                Stmt::Return(Some(e)) => return Ok(Some(self.value(e)?)),
                Stmt::Return(None) => return Err("a `return` without a value".into()),
                Stmt::If(c, then, other) => {
                    let cond = self.value(c)?;
                    if let JExpr::Bool(b) = cond {
                        let branch = if b { then } else { other };
                        if let Some(v) = self.block(branch)? {
                            return Ok(Some(v));
                        }
                        continue;
                    }
                    // A guard: the branch returns, the rest of the body is the other case.
                    let saved = self.env.clone();
                    let t = self.block(then)?;
                    self.env = saved.clone();
                    let Some(t) = t else {
                        return Err(format!(
                            "a branch on `{}` that changes values, known only at run time",
                            show(c)
                        ));
                    };
                    let mut rest: Vec<Stmt> = other.clone();
                    rest.extend(stmts[i + 1..].iter().cloned());
                    let e = self.block(&rest)?;
                    self.env = saved;
                    let Some(e) = e else {
                        return Err("a path through the body that returns nothing".into());
                    };
                    return Ok(Some(JExpr::Ternary(
                        Box::new(cond),
                        Box::new(t),
                        Box::new(e),
                    )));
                }
                Stmt::Expr(JExpr::Assign("=", target, v)) => {
                    let JExpr::Name(n) = target.as_ref() else {
                        return Err(format!("an assignment to `{}`", show(target)));
                    };
                    let v = self.value(v)?;
                    self.env.insert(n.clone(), v);
                }
                Stmt::Expr(JExpr::Call(Some(recv), m, a)) => self.effect(recv, m, a)?,
                Stmt::Expr(e) => return Err(format!("the statement `{}`", show(e))),
                Stmt::Unsupported(kw) => return Err(format!("a `{kw}` statement")),
            }
        }
        Ok(None)
    }

    /// A call made for its effect: the `Calendar` and `DateFormat` setters the recognisers follow.
    fn effect(&mut self, recv: &JExpr, m: &str, a: &[JExpr]) -> Result<(), String> {
        let JExpr::Name(var) = recv else {
            return Err(format!("the call `{m}(…)` on a computed value"));
        };
        let current = self.env.get(var).cloned();
        let args: Vec<JExpr> = a.iter().map(|x| self.value(x)).collect::<Result<_, _>>()?;
        let updated = match (current, m, args.as_slice()) {
            // `cal.setTime(d)` on `Calendar.getInstance()`.
            (Some(JExpr::Call(Some(c), g, _)), "setTime", [d])
                if g == "getInstance"
                    && matches!(c.as_ref(), JExpr::Name(n) if n == "Calendar") =>
            {
                inline_call("cal", vec![d.clone()])
            }
            // `cal.set(Calendar.F, 0)`: the field is cleared.
            (
                Some(JExpr::Call(Some(c), op, mut cargs)),
                "set",
                [JExpr::Field(k, f), JExpr::Int(0)],
            ) if is_inline(&c)
                && op == "cal"
                && matches!(k.as_ref(), JExpr::Name(n) if n == "Calendar") =>
            {
                cargs.push(JExpr::Str(f.clone()));
                inline_call("cal", cargs)
            }
            // `df.setTimeZone(TimeZone.getTimeZone("UTC"))` on `FastDateParser.getInstance(fmt)`.
            (
                Some(JExpr::Call(Some(c), g, fargs)),
                "setTimeZone",
                [JExpr::Call(Some(tz), gt, z)],
            ) if g == "getInstance"
                && matches!(c.as_ref(), JExpr::Name(n) if n == "FastDateParser")
                && gt == "getTimeZone"
                && matches!(tz.as_ref(), JExpr::Name(n) if n == "TimeZone")
                && matches!(z.as_slice(), [JExpr::Str(u)] if u == "UTC" || u == "GMT") =>
            {
                inline_call("parser", fargs)
            }
            _ => return Err(format!("the call `{var}.{m}(…)`")),
        };
        self.env.insert(var.clone(), updated);
        Ok(())
    }

    /// An expression with every name replaced by what it stands for, and the recognised
    /// shapes rewritten into [`INLINE`] operations.
    fn value(&mut self, e: &JExpr) -> Result<JExpr, String> {
        let b = |x: JExpr| Box::new(x);
        Ok(match e {
            JExpr::Name(n) => self.env.get(n).cloned().unwrap_or_else(|| e.clone()),
            JExpr::Field(t, f) => JExpr::Field(b(self.value(t)?), f.clone()),
            JExpr::Unary(op, x) => JExpr::Unary(op, b(self.value(x)?)),
            JExpr::Binary(op, l, r) => JExpr::Binary(op, b(self.value(l)?), b(self.value(r)?)),
            JExpr::Ternary(c, x, y) => {
                JExpr::Ternary(b(self.value(c)?), b(self.value(x)?), b(self.value(y)?))
            }
            JExpr::Cast(t, x) => JExpr::Cast(t.clone(), b(self.value(x)?)),
            // A call of another method of the same routine.
            JExpr::Call(None, m, a) => {
                let a = a.iter().map(|x| self.value(x)).collect::<Result<_, _>>()?;
                JExpr::Call(Some(b(JExpr::Name(self.class.to_string()))), m.clone(), a)
            }
            JExpr::Call(Some(recv), m, a) => {
                let r = self.value(recv)?;
                let a: Vec<JExpr> = a.iter().map(|x| self.value(x)).collect::<Result<_, _>>()?;
                self.call(r, m, a)?
            }
            JExpr::New(t, a) if t == "Date" || t == "java.util.Date" => {
                let [ms] = a.as_slice() else {
                    return Err("`new Date` without one argument".into());
                };
                let ms = self.value(ms)?;
                date_of_millis(&ms).ok_or_else(|| format!("`new Date({})`", show(&ms)))?
            }
            JExpr::Int(_)
            | JExpr::Float(_)
            | JExpr::Str(_)
            | JExpr::Char(_)
            | JExpr::Bool(_)
            | JExpr::Null => e.clone(),
            other => return Err(format!("the expression `{}`", show(other))),
        })
    }

    fn call(&mut self, r: JExpr, m: &str, a: Vec<JExpr>) -> Result<JExpr, String> {
        Ok(match (&r, m, a.as_slice()) {
            (JExpr::Call(Some(c), op, cargs), "getTime", []) if is_inline(c) && op == "cal" => {
                let (d, cleared) = cargs.split_first().ok_or("an empty calendar")?;
                let fields: Vec<&str> = cleared
                    .iter()
                    .filter_map(|x| match x {
                        JExpr::Str(s) => Some(s.as_str()),
                        _ => None,
                    })
                    .collect();
                let unit = calendar_unit(&fields).ok_or_else(|| {
                    format!("a calendar with the fields {} cleared", fields.join(", "))
                })?;
                self.notes.push(NOTE_CALENDAR_ZONE.into());
                inline_call("trunc", vec![JExpr::Str(unit.into()), d.clone()])
            }
            (JExpr::Call(Some(c), op, fargs), "parse", [s]) if is_inline(c) && op == "parser" => {
                self.notes.push(NOTE_UTC_PARSE.into());
                JExpr::Call(
                    Some(Box::new(JExpr::Name("TalendDate".into()))),
                    "parseDate".into(),
                    vec![fargs.first().cloned().unwrap_or(JExpr::Null), s.clone()],
                )
            }
            (JExpr::Call(Some(c), g, fargs), "parse", [s])
                if g == "getInstance"
                    && matches!(c.as_ref(), JExpr::Name(n) if n == "FastDateParser") =>
            {
                JExpr::Call(
                    Some(Box::new(JExpr::Name("TalendDate".into()))),
                    "parseDate".into(),
                    vec![fargs.first().cloned().unwrap_or(JExpr::Null), s.clone()],
                )
            }
            (_, "isNaN", []) => inline_call("isNaN", vec![r.clone()]),
            _ => JExpr::Call(Some(Box::new(r)), m.into(), a),
        })
    }
}

/// `new Date(<ms>)` over the shapes epoch milliseconds take in routine bodies:
/// `d.getTime()`, `d.getTime() + Math.round(x)`, and `Math.round(<that> / 1000.0) * 1000`.
fn date_of_millis(ms: &JExpr) -> Option<JExpr> {
    match ms {
        JExpr::Call(Some(d), m, a) if m == "getTime" && a.is_empty() => Some(d.as_ref().clone()),
        JExpr::Binary("+", l, r) => {
            let d = match l.as_ref() {
                JExpr::Call(Some(d), m, a) if m == "getTime" && a.is_empty() => d.as_ref().clone(),
                _ => return None,
            };
            let x = math_round(r)?;
            Some(inline_call("addMillis", vec![d, x]))
        }
        JExpr::Binary("*", l, r) if matches!(r.as_ref(), JExpr::Int(1000)) => {
            let inner = math_round(l)?;
            let JExpr::Binary("/", ms, k) = inner else {
                return None;
            };
            if !matches!(k.as_ref(), JExpr::Float(f) if f.trim_end_matches(['d', 'D']) == "1000.0")
            {
                return None;
            }
            Some(inline_call("roundSecond", vec![date_of_millis(&ms)?]))
        }
        _ => None,
    }
}

/// `Math.round(x)` → `x`.
fn math_round(e: &JExpr) -> Option<JExpr> {
    match e {
        JExpr::Call(Some(m), r, a)
            if r == "round"
                && a.len() == 1
                && matches!(m.as_ref(), JExpr::Name(n) if n == "Math") =>
        {
            Some(a[0].clone())
        }
        _ => None,
    }
}

/// The unit a calendar truncates to when exactly a suffix of its time fields is cleared.
fn calendar_unit(cleared: &[&str]) -> Option<&'static str> {
    let has = |f: &str| cleared.contains(&f);
    let n = cleared.len();
    let all = |fs: &[&str]| fs.len() == n && fs.iter().all(|f| has(f));
    if all(&["MILLISECOND"]) {
        Some("second")
    } else if all(&["SECOND", "MILLISECOND"]) {
        Some("minute")
    } else if all(&["MINUTE", "SECOND", "MILLISECOND"]) {
        Some("hour")
    } else if all(&["HOUR_OF_DAY", "MINUTE", "SECOND", "MILLISECOND"]) {
        Some("day")
    } else {
        None
    }
}

fn show(e: &JExpr) -> String {
    let t = format!("{e:?}");
    if t.chars().count() > 80 {
        format!("{}…", t.chars().take(80).collect::<String>())
    } else {
        t
    }
}

const NOTE_CALENDAR_ZONE: &str = "a `Calendar` truncates in the JVM's time zone: equal to `date_trunc` on the local time Talend reads, except across a daylight-saving change at midnight";
const NOTE_UTC_PARSE: &str = "the routine parses in UTC: equal when the job runs with the JVM in UTC (the plan's zone); in another zone Talend's result is shifted by the zone's offset";

#[cfg(test)]
mod tests {
    use super::*;

    fn routine(source: &str) -> Vec<Routine> {
        vec![Routine {
            name: "HashUtil".into(),
            version: "0.1".into(),
            path: "code/routines/HashUtil_0.1.item".into(),
            system: false,
            source: Some(source.into()),
            methods: vec!["h".into()],
        }]
    }

    #[test]
    fn digest_bodies_are_recognised_with_their_case_null_and_charset() {
        let upper = routine(
            r#"public class HashUtil { public static String h(String input) { try {
            MessageDigest md = MessageDigest.getInstance("MD5");
            byte[] d = md.digest(input.getBytes());
            StringBuilder sb = new StringBuilder();
            for (byte b : d) { sb.append(String.format("%02X", b)); }
            return sb.toString(); } catch (Exception e) { throw new RuntimeException(e); } } }"#,
        );
        let d = digest(&upper, "HashUtil", "h").unwrap();
        assert_eq!(d.func, Func::Md5Hex);
        assert!(d.upper && !d.null_safe && !d.utf8);
        let padded = routine(
            r#"public class HashUtil { public static String h(String input) {
            if (input == null) { return null; }
            MessageDigest md = MessageDigest.getInstance("SHA-256");
            byte[] hash = md.digest(input.getBytes("UTF-8"));
            StringBuilder hexString = new StringBuilder();
            for (byte b : hash) { String hex = Integer.toHexString(0xff & b);
              if(hex.length() == 1) hexString.append('0'); hexString.append(hex); }
            return hexString.toString(); } }"#,
        );
        let d = digest(&padded, "HashUtil", "h").unwrap();
        assert_eq!(d.func, Func::Sha256Hex);
        assert!(!d.upper && d.null_safe && d.utf8);
    }

    #[test]
    fn an_unpadded_hex_or_another_body_is_not_a_digest() {
        let unpadded = routine(
            r#"public class HashUtil { public static String h(String input) {
            MessageDigest md = MessageDigest.getInstance("MD5");
            byte[] d = md.digest(input.getBytes());
            StringBuilder sb = new StringBuilder();
            for (byte b : d) { sb.append(Integer.toHexString(0xff & b)); }
            return sb.toString(); } }"#,
        );
        assert_eq!(digest(&unpadded, "HashUtil", "h"), None);
        let other = routine(
            "public class HashUtil { public static String h(String input) { return input.trim(); } }",
        );
        assert_eq!(digest(&other, "HashUtil", "h"), None);
        assert_eq!(digest(&other, "Other", "h"), None);
    }

    fn named(name: &str, source: &str) -> Vec<Routine> {
        vec![Routine {
            name: name.into(),
            version: "0.1".into(),
            path: format!("code/routines/{name}_0.1.item"),
            system: false,
            source: Some(source.into()),
            methods: vec![],
        }]
    }

    fn col(c: &str) -> JExpr {
        JExpr::Field(Box::new(JExpr::Name("row1".into())), c.into())
    }

    const HISTORY: &str = r#"package routines;
import java.util.Calendar;
public class RoutineHistoryETL {
    /** {talendTypes} Date */
    public static Date startOfDay(Date date) {
        if (date == null) {
            return null;
        }
        Calendar cal = Calendar.getInstance();       // get calendar instance
        cal.setTime(date);
        cal.set(Calendar.HOUR_OF_DAY, 0);
        cal.set(Calendar.MINUTE, 0);
        cal.set(Calendar.SECOND, 0);
        cal.set(Calendar.MILLISECOND, 0);
        return cal.getTime();
    }
    public static Date startOfSecond(Date date) {
        if (date == null) { return date; }
        Calendar cal = Calendar.getInstance();
        cal.setTime(date);
        cal.set(Calendar.MILLISECOND, 0);
        return cal.getTime();
    }
    public static Date odd(Date date) {
        Calendar cal = Calendar.getInstance();
        cal.setTime(date);
        cal.set(Calendar.MINUTE, 0);
        return cal.getTime();
    }
    public static int loop(int n) {
        int s = 0;
        for (int i = 0; i < n; i++) { s += i; }
        return s;
    }
}"#;

    #[test]
    fn methods_are_read_with_their_parameters_and_return_type() {
        let m = methods(HISTORY);
        let names: Vec<&str> = m.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["startOfDay", "startOfSecond", "odd", "loop"]);
        assert_eq!(m[0].returns, "Date");
        assert_eq!(m[0].params, [("Date".to_string(), "date".to_string())]);
        assert!(m[0].body.contains("cal.getTime()") && !m[0].body.contains("calendar instance"));
    }

    #[test]
    fn a_calendar_truncation_becomes_date_trunc_behind_its_guard() {
        let r = named("RoutineHistoryETL", HISTORY);
        let i = inline(&r, "RoutineHistoryETL", "startOfDay", &[col("d")]).unwrap();
        let JExpr::Ternary(c, t, e) = &i.expr else {
            panic!("{:?}", i.expr)
        };
        assert!(matches!(c.as_ref(), JExpr::Binary("==", _, n) if **n == JExpr::Null));
        assert_eq!(**t, JExpr::Null);
        assert_eq!(
            **e,
            inline_call("trunc", vec![JExpr::Str("day".into()), col("d")])
        );
        assert!(i.notes.iter().any(|n| n.contains("JVM's time zone")));
        let i = inline(&r, "RoutineHistoryETL", "startOfSecond", &[col("d")]).unwrap();
        assert!(format!("{:?}", i.expr).contains("\"second\""));
        // Fields cleared that are not a suffix of the time, or a loop, are named.
        let e = inline(&r, "RoutineHistoryETL", "odd", &[col("d")]).unwrap_err();
        assert!(e.contains("fields MINUTE cleared"), "{e}");
        let e = inline(&r, "RoutineHistoryETL", "loop", &[col("n")]).unwrap_err();
        assert!(e.contains("a `for` statement"), "{e}");
    }

    const NETCDF: &str = r#"public class NetCDFUtils {
    public static Date addDays(Date referenceDate, Double days, boolean nearestSecond) {
        if (days == null || days.isNaN()) return null;
        long referenceMillis = referenceDate.getTime();
        long resultMillis = referenceMillis + Math.round(days * 24.0 * 60.0 * 60.0 * 1000);
        if (nearestSecond) {
            resultMillis = Math.round(resultMillis/1000.0)*1000;
        }
        return new Date(resultMillis);
    }
    public static Date addDays(String stringDate, String format, Double days, boolean nearestSecond) {
        try {
            if (stringDate == null || stringDate.equals("")) return null;
            DateFormat df = FastDateParser.getInstance(format);
            df.setTimeZone(TimeZone.getTimeZone("UTC"));
            Date date = df.parse(stringDate);
            return addDays(date, days, nearestSecond);
        } catch (ParseException e) {
            throw new RuntimeException(e);
        }
    }
    public static Date addDays(String stringDate, String format, Double days) {
        return addDays(stringDate, format, days, false);
    }
}"#;

    #[test]
    fn overloads_delegation_parsing_and_millisecond_arithmetic_are_followed() {
        let r = named("NetCDFUtils", NETCDF);
        let args = [
            JExpr::Str("1950-01-01 00:00:00".into()),
            JExpr::Str("yyyy-MM-dd HH:mm:ss".into()),
            col("TIME"),
        ];
        // Three arguments, the first a string: the delegating overload.
        let i = inline(&r, "NetCDFUtils", "addDays", &args).unwrap();
        let text = format!("{:?}", i.expr);
        assert!(text.contains("Bool(false)"), "{text}");
        // Its call of the four-argument form, inlined in turn.
        let JExpr::Call(_, _, a4) = &i.expr else {
            panic!("{text}")
        };
        let i4 = inline(&r, "NetCDFUtils", "addDays", a4).unwrap();
        let JExpr::Ternary(_, _, rest) = &i4.expr else {
            panic!("{:?}", i4.expr)
        };
        let JExpr::Call(_, _, a3) = rest.as_ref() else {
            panic!("{rest:?}")
        };
        assert!(
            matches!(&a3[0], JExpr::Call(Some(t), m, _) if m == "parseDate" && **t == JExpr::Name("TalendDate".into()))
        );
        assert!(i4.notes.iter().any(|n| n.contains("parses in UTC")));
        let i3 = inline(&r, "NetCDFUtils", "addDays", a3).unwrap();
        let t3 = format!("{:?}", i3.expr);
        assert!(
            t3.contains("\"addMillis\"") && t3.contains("\"isNaN\"") && !t3.contains("roundSecond"),
            "{t3}"
        );
        // To the nearest second when the flag is a literal true; a flag known only at run time
        // is named.
        let mut a = a3.clone();
        a[2] = JExpr::Bool(true);
        assert!(
            format!(
                "{:?}",
                inline(&r, "NetCDFUtils", "addDays", &a).unwrap().expr
            )
            .contains("roundSecond")
        );
        a[2] = col("flag");
        let e = inline(&r, "NetCDFUtils", "addDays", &a).unwrap_err();
        assert!(e.contains("known only at run time"), "{e}");
    }

    #[test]
    fn what_is_outside_the_subset_is_named() {
        let r = named(
            "U",
            r#"public class U {
                public static Geometry p(Double x) { return null; }
                public static String a(String s) { try { return s; } catch (Exception e) { return null; } }
                public static String b(String s) { x = s; return s; }
                public static String c(String s) { return s.trim(); }
                public static String c(Integer s) { return null; }
            }"#,
        );
        let e = |m: &str, a: JExpr| inline(&r, "U", m, &[a]).unwrap_err();
        assert!(e("p", col("x")).contains("returns a `Geometry`"));
        assert!(e("a", col("x")).contains("a `try` statement"));
        assert!(e("c", col("x")).contains("2 overloads"));
        assert!(inline(&r, "U", "c", &[JExpr::Str("x".into())]).is_ok());
        assert!(e("zz", col("x")).contains("is not in the project"));
    }

    #[test]
    fn a_comment_or_a_string_does_not_end_a_method() {
        let m = methods(
            "public class Q { public static String f(String s) { /* } */ return \"}\" + s; // }\n } }",
        );
        assert_eq!(m.len(), 1);
        assert!(m[0].body.contains("return \"}\" + s;"), "{:?}", m[0].body);
    }
}
