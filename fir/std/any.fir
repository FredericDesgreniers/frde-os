pub fn type_name<T: ?Sized>() -> &static str { unsafe { crate::intrinsics::type_name::<T>() } }
