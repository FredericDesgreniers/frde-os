//! Numbers that types need, such as the length of an array, before anything can run.
use crate::{ast::{BinOp, Expr, ExprKind, Lit, Path, L}, defs::*, ty::*, util::*};

/// Work out what most of them are made of. Where it can't be done, that place is returned.
pub fn number(s: &Scope, e: L<Expr>) -> Result<i128, Span> {
    let bad = Err(e.span);
    match e.kind {
        ExprKind::Paren(e) => number(s, e),
        ExprKind::Lit(Lit::Int(v, _)) => Ok(v as i128),
        ExprKind::Lit(Lit::Char(c)) => Ok(c as i128),
        ExprKind::Lit(Lit::Byte(c)) => Ok(c as i128),
        ExprKind::Lit(Lit::Bool(b)) => Ok(b as i128),
        ExprKind::Neg(a) => Ok(-number(s, a)?),
        ExprKind::Not(a) => Ok(!number(s, a)?),
        ExprKind::Cast(a, t) => {
            let v = number(s, a)?;
            match *s.ty(t) {
                Kind::Int(i) => Ok(i.wrap(v)),
                _ => bad,
            }
        }
        ExprKind::Bin(op, a, b) => {
            let (a, b) = (number(s, a)?, number(s, b)?);
            let r = match op {
                BinOp::Add => a.checked_add(b),
                BinOp::Sub => a.checked_sub(b),
                BinOp::Mul => a.checked_mul(b),
                BinOp::Div => a.checked_div(b),
                BinOp::Rem => a.checked_rem(b),
                BinOp::And => Some(a & b),
                BinOp::Or => Some(a | b),
                BinOp::Xor => Some(a ^ b),
                BinOp::Shl => a.checked_shl(b as u32),
                BinOp::Shr => a.checked_shr(b as u32),
                BinOp::Eq => Some((a == b) as i128),
                BinOp::Ne => Some((a != b) as i128),
                BinOp::Lt => Some((a < b) as i128),
                BinOp::Le => Some((a <= b) as i128),
                BinOp::Gt => Some((a > b) as i128),
                BinOp::Ge => Some((a >= b) as i128),
            };
            r.ok_or(e.span)
        }
        ExprKind::Block(b, None) if b.stmts.is_empty() && b.items.is_empty() => b.last.map_or(bad, |e| number(s, e)),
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
                None => slow(s, e),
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
            slow(s, e)
        }
        ExprKind::Method(a, m, []) if m.name.sym.str() == "trailing_zeros" => match number(s, a)? {
            0 => slow(s, e),
            v => Ok(v.trailing_zeros() as i128),
        },
        _ => slow(s, e),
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
    number(&Scope::of(it.module, &it.generics, it.owner), b.expr)
}
/// Run it, as any other code.
fn slow(s: &Scope, e: L<Expr>) -> Result<i128, Span> {
    let _ = s;
    Err(e.span)
}
/// A constant that is a number, where its value decides what is compiled.
pub fn value_of(c: u32, args: Tys) -> Option<i128> {
    if args.is_empty() { of_const(c).ok() } else { None }
}
