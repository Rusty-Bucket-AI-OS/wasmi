//! `table.grow` that runs out of fuel resumes at itself and not at an earlier instruction.

use wasmi::{Config, Engine, Linker, Module, Store, TypedResumableCall};

/// The fuel for the call and for each time it resumes, on top of what is required.
const SLICE: u64 = 100_000;

/// Calls the export `f` of `wat` with `burn`, refueling it as often as it runs out of fuel.
///
/// Returns its result and how often it ran out of fuel at `table.grow`.
fn run(wat: &str, burn: i32) -> (i32, usize) {
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = Module::new(&engine, wat).unwrap();
    let mut store = Store::new(&engine, ());
    store.set_fuel(SLICE).unwrap();
    let instance = <Linker<()>>::new(&engine)
        .instantiate_and_start(&mut store, &module)
        .unwrap();
    let f = instance.get_typed_func::<i32, i32>(&store, "f").unwrap();
    let mut call = f.call_resumable(&mut store, burn).unwrap();
    let mut paused = 0;
    loop {
        match call {
            TypedResumableCall::Finished(result) => return (result, paused),
            TypedResumableCall::OutOfFuel(state) => {
                // Note: nothing else in these modules costs nearly as much.
                paused += usize::from(state.required_fuel() > 1_000);
                store.set_fuel(SLICE + state.required_fuel()).unwrap();
                call = state.resume(&mut store).unwrap();
            }
            TypedResumableCall::HostTrap(_) => unreachable!("there are no host functions"),
        }
    }
}

/// Runs `wat` with a wide range of fuel left at its `table.grow`, and checks that some runs were paused there.
fn check(wat: &str, expected: i32) {
    let mut paused = 0;
    for burn in (1_000..60_000).step_by(500) {
        let (result, times) = run(wat, burn);
        assert_eq!(result, expected, "burn = {burn}, paused at `table.grow` {times} times");
        paused += times;
    }
    assert!(paused > 0, "no run was ever out of fuel at `table.grow`");
}

/// What comes between the last call and `table.grow` is executed once.
#[test]
fn table_grow_out_of_fuel_repeats_nothing() {
    let wat = r#"
        (module
            (table 1 funcref)
            (global $n (mut i32) (i32.const 0))
            (func $burn (param i32)
                (loop $continue
                    (local.set 0 (i32.sub (local.get 0) (i32.const 1)))
                    (br_if $continue (i32.gt_s (local.get 0) (i32.const 0)))
                )
            )
            (func (export "f") (param i32) (result i32)
                (call $burn (local.get 0))
                (global.set $n (i32.add (global.get $n) (i32.const 1)))
                (drop (table.grow (ref.null func) (i32.const 100000)))
                (global.get $n)
            )
        )
    "#;
    check(wat, 1);
}

/// A call's result that was used before `table.grow` stays what it was.
#[test]
fn table_grow_out_of_fuel_keeps_operands() {
    let wat = r#"
        (module
            (type $t (func (result i32)))
            (table 1 funcref)
            (elem declare func $seven)
            (func $seven (type $t) (i32.const 7))
            (func $burn (param i32) (result funcref)
                (loop $continue
                    (local.set 0 (i32.sub (local.get 0) (i32.const 1)))
                    (br_if $continue (i32.gt_s (local.get 0) (i32.const 0)))
                )
                (ref.func $seven)
            )
            (func (export "f") (param i32) (result i32)
                (table.set (i32.const 0) (call $burn (local.get 0)))
                (drop (table.grow (ref.null func) (i32.const 100000)))
                (call_indirect (type $t) (i32.const 0))
            )
        )
    "#;
    check(wat, 7);
}
