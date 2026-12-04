//! A deletion awaiting confirmation is asked about by itself, before the
//! plan; `--yes` does not confirm it, `--confirm-delete` does.

use super::*;

/// Pull `work/r`, then delete it here: "deleted on leaf".
fn deletion_bed() -> (Bed, Home) {
    let (bed, home) = pull_bed();
    let y = Args {
        yes: true,
        ..tty(&bed)
    };
    assert_eq!(cli(&bed, &home, &y, vec![]).code, 0);
    std::fs::remove_dir_all(bed.leaf_hd.join("work/r")).unwrap();
    (bed, home)
}

#[test]
fn a_deletion_is_asked_about_by_itself_before_the_plan() {
    let (bed, home) = deletion_bed();
    let r = cli(&bed, &home, &tty(&bed), vec![answer("y"), answer("y")]);
    assert_eq!(r.code, 0, "{}", r.out);
    assert!(
        r.out
            .contains("work/r: deleted on leaf — would remove 1 file on home"),
        "{}",
        r.out
    );
    assert_eq!(r.sent[1], "sync expect:true confirm:[\"work/r\"]");
    assert!(!bed.home_hd.join("work/r/README").exists());
}

#[test]
fn a_deletion_not_confirmed_stops_everything() {
    for lines in [vec![answer("n")], vec![ctrl_c()], vec![]] {
        let (bed, home) = deletion_bed();
        let before = everything(&bed);
        let r = cli(&bed, &home, &tty(&bed), lines);
        assert_eq!(r.code, 2);
        assert_eq!(r.sent, ["dry-run"]);
        assert!(
            r.out.contains("not confirmed; nothing written"),
            "{}",
            r.out
        );
        assert_eq!(everything(&bed), before);
    }
}

#[test]
fn yes_does_not_confirm_a_deletion_but_confirm_delete_does() {
    let (bed, home) = deletion_bed();
    let before = everything(&bed);
    let y = Args {
        yes: true,
        interactive: false,
        ..tty(&bed)
    };
    let r = cli(&bed, &home, &y, vec![]);
    assert_eq!(r.code, 2);
    assert!(r.err.contains("--confirm-delete work/r"), "{}", r.err);
    assert!(r.out.is_empty(), "a hook's report goes to stderr");
    assert_eq!(everything(&bed), before);

    let y = Args {
        confirm_delete: vec!["~/work/r".into()],
        ..y
    };
    let r = cli(&bed, &home, &y, vec![]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.contains("delete on home"), "{}", r.out);
    assert!(!bed.home_hd.join("work/r/README").exists());
}
