use crate::{CategoryDefinition, CategoryId};

pub(super) fn definitions() -> Vec<CategoryDefinition> {
    [
        ("pc", "PC情報", 1),
        ("cpu", "CPU", 2),
        ("network", "Network", 3),
        ("appli", "Appli", 4),
        ("printer", "Printer", 5),
        ("device", "Device", 6),
        ("wmi", "WMI", 7),
        ("update", "Update", 8),
        ("task", "Task", 9),
        ("security", "Security", 10),
    ]
    .into_iter()
    .map(|(id, _label, sort_order)| CategoryDefinition {
        id: CategoryId::new(id).expect("built-in category id"),
        name_key: format!("category.{id}.name"),
        description_key: format!("category.{id}.description"),
        sort_order,
    })
    .collect()
}
