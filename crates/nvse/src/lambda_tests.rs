//! Tests of the lambdas' plugin-side clean-up, against the xNVSE 6.4.9 source it translates.

use super::*;
use std::cell::RefCell;

const AREA: u32 = 0x0200_0000;
const PARENT: u32 = AREA + 0x100;
const OTHER_PARENT: u32 = AREA + 0x200;
const LAMBDA_A: u32 = AREA + 0x1000;
const LAMBDA_B: u32 = AREA + 0x1100;
const KEPT: u32 = AREA + 0x1200;

thread_local! {
    static FREED: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

fn free(_: &mut Engine, a: &[u32]) -> Ret {
    FREED.with(|f| f.borrow_mut().push(a[0]));
    Ret::default()
}

/// No console yet: `Console_Print` prints nothing.
fn no_console(_: &mut Engine, _: &[u32]) -> Ret {
    Ret::default()
}

/// `DeleteAllForParentScript`: the parent's lambdas freed of their data and lists and forgotten
/// (their forms kept), a lambda that captured one forgets its captures, kept lists dropped; a
/// lambda of another parent stays.
#[test]
fn a_parents_lambdas_are_invalidated() {
    let mut e = Engine::new();
    e.map(AREA, 0x1_0000);
    e.register(FORM_HEAP_FREE, free);
    e.register(0x0071_b160, no_console);
    for (lambda, data) in [(LAMBDA_A, 0xa0u32), (LAMBDA_B, 0xb0), (KEPT, 0xc0)] {
        e.mem.set_u32(lambda + SCRIPT_DATA, AREA + data);
        for off in [SCRIPT_REF_LIST, SCRIPT_VAR_LIST] {
            e.mem.set_u32(lambda + off, 7);
            e.mem.set_u32(lambda + off + 4, 9);
        }
    }
    let st = state(&mut e);
    for (lambda, parent) in [(LAMBDA_A, PARENT), (LAMBDA_B, PARENT), (KEPT, OTHER_PARENT)] {
        st.lambdas.insert(
            lambda,
            Context {
                parent_script: parent,
                parent_list: AREA + 0x500,
                captured: Some(if lambda == KEPT {
                    vec![LAMBDA_B]
                } else {
                    Vec::new()
                }),
                ..Context::default()
            },
        );
        st.by_position.insert((lambda, 1), lambda);
    }
    st.saved.insert(AREA + 0x500, SavedList::default());

    delete_all_for_parent(&mut e, PARENT);

    let mut freed = FREED.with(|f| f.borrow_mut().drain(..).collect::<Vec<_>>());
    freed.sort_unstable();
    assert_eq!(freed, [AREA + 0xa0, AREA + 0xb0]);
    for lambda in [LAMBDA_A, LAMBDA_B] {
        assert!(!is_lambda(&e, lambda));
        assert_eq!(e.mem.u32(lambda + SCRIPT_DATA), 0);
        for off in [SCRIPT_REF_LIST, SCRIPT_VAR_LIST] {
            assert_eq!(
                [e.mem.u32(lambda + off), e.mem.u32(lambda + off + 4)],
                [0, 0]
            );
        }
    }
    assert!(is_lambda(&e, KEPT));
    assert_eq!(
        e.mem.u32(KEPT + SCRIPT_DATA),
        AREA + 0xc0,
        "another parent's"
    );
    let kept = context(&e, KEPT).unwrap();
    assert_eq!(kept.captured, None, "it captured one of them");
    let st = state(&mut e);
    assert_eq!(st.by_position.len(), 1);
    assert!(st.saved.is_empty());
}
