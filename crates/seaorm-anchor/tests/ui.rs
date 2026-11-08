//! Compile-time diagnostics of the derive macros.
#[test]
fn derive_macros_report_mistakes_at_the_right_place() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui/*.rs");
}
