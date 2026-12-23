//! Keeps the TypeScript definitions of the front end equal to the Rust types.
//!
//! `UPDATE_BINDINGS=1 cargo test -p ssp-proto --features ts` (or `make bindings`) rewrites them.

#![cfg(feature = "ts")]
#![allow(clippy::unwrap_used, reason = "tests")]

use ssp_proto::{ErrorCode, ProtoError, calls::typescript_calls};
use std::{any::TypeId, collections::BTreeMap, collections::BTreeSet, fmt::Write, fs, path::Path};
use ts_rs::{Config, TS, TypeVisitor};

/// Collects the declaration of every type the calls use.
struct Declarations {
    config: Config,
    seen: BTreeSet<TypeId>,
    text: BTreeMap<String, String>,
}

impl TypeVisitor for Declarations {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        if !self.seen.insert(TypeId::of::<T>()) {
            return;
        }
        T::visit_dependencies(self);
        T::visit_generics(self);
        // Only our own types have an output file. Strings, lists and options do not.
        if T::output_path().is_some() {
            let docs = T::docs().unwrap_or_default();
            let entry = format!("{docs}export {}\n", T::decl(&self.config));
            self.text.insert(T::ident(&self.config), entry);
        }
    }
}

#[test]
fn the_front_end_has_the_current_types() {
    let config = Config::new().with_large_int("number");
    let mut found = Declarations {
        config: Config::new().with_large_int("number"),
        seen: BTreeSet::new(),
        text: BTreeMap::new(),
    };
    let rows = typescript_calls(&config, &mut found);
    found.visit::<ProtoError>();
    found.visit::<ErrorCode>();

    let mut text =
        String::from("// Generated from crates/ssp-proto by `make bindings`. Do not edit.\n\n");
    for entry in found.text.values() {
        writeln!(text, "{entry}").unwrap();
    }
    text.push_str("/** Every request of the agent: its arguments and its answer. */\n");
    text.push_str("export type Calls = {\n");
    for (name, args, reply) in rows {
        writeln!(text, "  {name}: {{ args: {args}; reply: {reply} }};").unwrap();
    }
    text.push_str("};\n");

    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src/lib/api/bindings.ts");
    if std::env::var_os("UPDATE_BINDINGS").is_some() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        return;
    }
    assert!(
        fs::read_to_string(&path).unwrap_or_default() == text,
        "the TypeScript types are out of date: run `make bindings`"
    );
}
