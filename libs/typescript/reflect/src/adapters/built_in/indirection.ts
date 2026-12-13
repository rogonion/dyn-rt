// Built-in adapter: indirections — port of
// libs/rust/reflect/src/adapters/built_in/indirection/*.rs.
//
// TS has no pointer wrappers (Box/Rc/Arc/RefCell/Mutex): values are already
// references, so an "indirection" has no runtime analogue and `reflectRef`
// never returns `Indirection`. The Rust semantics — an indirection delegates
// clone/apply/access to its inner value, it does not re-wrap — is automatic
// here: there is nothing between the caller and the value.
//
// The `Indirection` kind stays in the `ReflectKind` union for parity with the
// Rust enum. If a user type wants wrapper semantics, model it as a Class with
// a single inner field and route through the struct adapter.
