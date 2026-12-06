use super::y_sort;

#[test]
fn lower_world_y_sorts_in_front() {
    assert!(y_sort(-10.0) > y_sort(10.0));
}
