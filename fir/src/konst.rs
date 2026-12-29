//! Numbers that types need, such as the length of an array, before anything can run.
use crate::{ast::{BinOp, Expr, ExprKind, GArg, Lit, Path, L}, defs::*, ty::*, util::*};

/// The length of something, or another number that fits in where it's asked for.
pub fn number(s: &Scope, e: L<Expr>) -> Result<i128, Span> {
    number_as(s, e, None)
}
/// Which kind of number this is, if the words say so.
fn kind(s: &Scope, e: L<Expr>) -> Option<Int> {
    match e.kind {
        ExprKind::Paren(e) | ExprKind::Neg(e) | ExprKind::Not(e) => kind(s, e),
        ExprKind::Lit(Lit::Int(_, t)) => Int::of(t),
        ExprKind::Lit(Lit::Byte(_)) => Some(Int::U8),
        ExprKind::Cast(_, t) => match *s.ty(t) {
            Kind::Int(i) => Some(i),
            _ => None,
        },
        ExprKind::Bin(BinOp::Shl | BinOp::Shr, a, _) => kind(s, a),
        ExprKind::Bin(op, a, b) if !compares(op) => kind(s, a).or_else(|| kind(s, b)),
        ExprKind::If(_, _, Some(e)) => kind(s, e),
        ExprKind::Block(b, None) => b.last.and_then(|e| kind(s, e)),
        ExprKind::Path(p) => {
            if let ([_, b], Some(i)) = (p.segs, Int::of(p.segs[0].name.sym)) {
                return if b.name.sym.str() == "BITS" { Some(Int::U32) } else { Some(i) };
            }
            match *const_ty(item(s, p)?) {
                Kind::Int(i) => Some(i),
                _ => None,
            }
        }
        ExprKind::Method(_, m, []) if m.name.sym == kw::len => Some(Int::Usize),
        _ => None,
    }
}
fn compares(op: BinOp) -> bool {
    matches!(op, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge)
}
/// Works out what most of them are made of. Where it can't be done, that place is returned.
/// `like` is the kind of number that has to come out, if that's known.
pub fn number_as(s: &Scope, e: L<Expr>, like: Option<Int>) -> Result<i128, Span> {
    let bad = Err(e.span);
    let like = like.or_else(|| kind(s, e));
    // What doesn't fit is a mistake, and the one who runs it says so.
    let fits = |v: Option<i128>| match (v, like) {
        (Some(v), Some(i)) if i.wrap(v) != v || i == Int::U128 && v < 0 => bad,
        (v, _) => v.ok_or(e.span),
    };
    match e.kind {
        ExprKind::Paren(e) => number_as(s, e, like),
        ExprKind::Lit(Lit::Int(v, _)) => Ok(v as i128),
        ExprKind::Lit(Lit::Char(c)) => Ok(c as i128),
        ExprKind::Lit(Lit::Byte(c)) => Ok(c as i128),
        ExprKind::Lit(Lit::Bool(b)) => Ok(b as i128),
        ExprKind::Neg(a) => fits(number_as(s, a, like)?.checked_neg()),
        ExprKind::Not(a) => {
            let v = number_as(s, a, like)?;
            match like {
                Some(i) => Ok(i.wrap(!v)),
                None if yes_or_no(s, a) => Ok((v == 0) as i128),
                None => bad,
            }
        }
        ExprKind::Cast(a, t) => {
            let v = number(s, a)?;
            match *s.ty(t) {
                Kind::Int(i) => Ok(i.wrap(v)),
                _ => bad,
            }
        }
        ExprKind::Bin(op, a, b) => {
            let like = if compares(op) { kind(s, a).or_else(|| kind(s, b)) } else { like };
            let shifts = matches!(op, BinOp::Shl | BinOp::Shr);
            let (a, b) = (number_as(s, a, like)?, number_as(s, b, if shifts { None } else { like })?);
            // The highest half of u128 looks like less than nothing here.
            if like == Some(Int::U128) && (a < 0 || b < 0) && !matches!(op, BinOp::And | BinOp::Or | BinOp::Xor | BinOp::Eq | BinOp::Ne | BinOp::Shl) {
                return bad;
            }
            let r = match op {
                BinOp::Add => a.checked_add(b),
                BinOp::Sub => a.checked_sub(b),
                BinOp::Mul => a.checked_mul(b),
                BinOp::Div => a.checked_div(b),
                BinOp::Rem => a.checked_rem(b),
                BinOp::And => return Ok(a & b),
                BinOp::Or => return Ok(a | b),
                BinOp::Xor => return Ok(a ^ b),
                BinOp::Shl | BinOp::Shr => {
                    let bits = like.map_or(127, |i| i.size() as i128 * 8);
                    if !(0..bits).contains(&b) {
                        return bad;
                    }
                    if op == BinOp::Shr {
                        return Ok(a >> b);
                    }
                    match like {
                        Some(i) => return Ok(i.wrap(a << b)),
                        None => a.checked_mul(1i128.checked_shl(b as u32).filter(|x| *x > 0).ok_or(e.span)?),
                    }
                }
                BinOp::Eq => Some((a == b) as i128),
                BinOp::Ne => Some((a != b) as i128),
                BinOp::Lt => Some((a < b) as i128),
                BinOp::Le => Some((a <= b) as i128),
                BinOp::Gt => Some((a > b) as i128),
                BinOp::Ge => Some((a >= b) as i128),
            };
            if compares(op) { r.ok_or(e.span) } else { fits(r) }
        }
        ExprKind::If(c, a, Some(b)) => if number(s, c)? != 0 { block(s, a, like) } else { number_as(s, b, like) },
        ExprKind::Block(b, None) => block(s, b, like),
        ExprKind::Path(p) => {
            if p.segs.len() == 2 && matches!(p.segs[1].name.sym.str(), "MAX" | "MIN" | "BITS") {
                if let Some(i) = Int::of(p.segs[0].name.sym) {
                    let bits = i.size() * 8;
                    return Ok(match (p.segs[1].name.sym.str(), i.signed()) {
                        ("BITS", _) => bits as i128,
                        ("MAX", true) => (1i128 << (bits - 1)).wrapping_sub(1),
                        ("MAX", false) => if bits == 128 { -1 } else { (1 << bits) - 1 },
                        (_, true) => (1i128 << (bits - 1)).wrapping_neg(),
                        _ => 0,
                    });
                }
            }
            match item(s, p) {
                Some(c) => of_const(c).map_err(|_| e.span),
                None => bad,
            }
        }
        ExprKind::Method(a, m, []) if m.name.sym == kw::len => {
            // The length of a constant list or text.
            if let ExprKind::Path(p) = a.kind {
                if let Some(c) = item(s, p) {
                    if let Kind::Array(_, n) = strip(const_ty(c)) {
                        if let Kind::Const(n) = *n {
                            return Ok(n);
                        }
                    }
                    if let Some(n) = konst(c).ast.value.and_then(|b| length(b.expr)) {
                        return Ok(n);
                    }
                }
            }
            bad
        }
        ExprKind::Call(f, []) => {
            let ExprKind::Path(p) = f.kind else { return bad };
            let last = p.segs.last().unwrap();
            match (last.name.sym.str(), last.args.map(|a| a.args)) {
                ("size_of" | "align_of", Some([GArg::Ty(t)])) => match (*s.ty(t), last.name.sym.str()) {
                    (Kind::Array(e, n), "size_of") => match (size(e), *n) {
                        (Some(e), Kind::Const(n)) => n.checked_mul(e).ok_or(f.span),
                        _ => bad,
                    },
                    (t, _) => size(mk(t)).ok_or(e.span),
                },
                _ => bad,
            }
        }
        ExprKind::Method(a, m, []) if m.name.sym.str() == "trailing_zeros" => match number(s, a)? {
            0 => bad,
            v => Ok(v.trailing_zeros() as i128),
        },
        _ => bad,
    }
}
/// How much memory one takes, for those where that isn't up to the compiler. It starts at a multiple of the same number.
fn size(t: Ty) -> Option<i128> {
    match *t {
        Kind::Int(i) => Some(i.size() as i128),
        Kind::Float(n) => Some(n as i128 / 8),
        Kind::Bool => Some(1),
        Kind::Char => Some(4),
        _ => None,
    }
}
fn block(s: &Scope, b: L<crate::ast::Block>, like: Option<Int>) -> Result<i128, Span> {
    match b.last {
        Some(e) if b.stmts.is_empty() && b.items.is_empty() => number_as(s, e, like),
        _ => Err(b.span),
    }
}
/// If this is true or false.
fn yes_or_no(s: &Scope, e: L<Expr>) -> bool {
    match e.kind {
        ExprKind::Paren(e) | ExprKind::Not(e) => yes_or_no(s, e),
        ExprKind::Lit(Lit::Bool(_)) => true,
        ExprKind::Bin(op, ..) => compares(op),
        ExprKind::Path(p) => item(s, p).is_some_and(|c| const_ty(c) == Ty::bool()),
        _ => false,
    }
}
fn strip(t: Ty) -> Kind {
    match *t {
        Kind::Ref(_, t) => strip(t),
        k => k,
    }
}
fn length(e: L<Expr>) -> Option<i128> {
    match e.kind {
        ExprKind::Ref(_, e) | ExprKind::Paren(e) => length(e),
        ExprKind::Array(l) => Some(l.len() as i128),
        ExprKind::Lit(Lit::Str(s)) => Some(s.str().len() as i128),
        ExprKind::Lit(Lit::ByteStr(s)) => Some(s.str().chars().count() as i128),
        _ => None,
    }
}
fn item(s: &Scope, p: &Path) -> Option<u32> {
    if p.of.is_some() {
        return None;
    }
    if p.segs[0].name.sym == kw::Self_ {
        let i = s.inside?;
        return impl_(i).consts.iter().find(|c| p.segs.len() == 2 && c.0 == p.segs[1].name.sym).map(|c| c.1);
    }
    match resolve(s.module, p, Space::Values) {
        Ok((Def::Const(c), n)) if n == p.segs.len() => Some(c),
        _ => None,
    }
}
pub fn of_const(c: u32) -> Result<i128, Span> {
    let it = konst(c);
    let Some(b) = it.ast.value else { return Err(it.name.span) };
    let like = match *const_ty(c) {
        Kind::Int(i) => Some(i),
        _ => None,
    };
    number_as(&Scope::of(it.module, &it.generics, it.owner), b.expr, like)
}
/// A constant that is a number, where its value decides what is compiled.
pub fn value_of(c: u32, args: Tys) -> Option<i128> {
    if args.is_empty() { of_const(c).ok() } else { None }
}
