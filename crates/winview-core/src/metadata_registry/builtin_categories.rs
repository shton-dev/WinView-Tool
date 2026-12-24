use crate::CategoryDefinition;
use crate::CategoryId;

pub(super) fn definitions() -> Vec<CategoryDefinition> {
    vec![
        CategoryDefinition {
            id: CategoryId::new("pc").expect("built-in category id"),
            name_key: "category.pc.name",
            description_key: "category.pc.description",
            sort_order: 1,
        },
        CategoryDefinition {
            id: CategoryId::new("cpu").expect("built-in category id"),
            name_key: "category.cpu.name",
            description_key: "category.cpu.description",
            sort_order: 2,
        },
        CategoryDefinition {
            id: CategoryId::new("network").expect("built-in category id"),
            name_key: "category.network.name",
            description_key: "category.network.description",
            sort_order: 3,
        },
        CategoryDefinition {
            id: CategoryId::new("appli").expect("built-in category id"),
            name_key: "category.appli.name",
            description_key: "category.appli.description",
            sort_order: 4,
        },
        CategoryDefinition {
            id: CategoryId::new("printer").expect("built-in category id"),
            name_key: "category.printer.name",
            description_key: "category.printer.description",
            sort_order: 5,
        },
        CategoryDefinition {
            id: CategoryId::new("device").expect("built-in category id"),
            name_key: "category.device.name",
            description_key: "category.device.description",
            sort_order: 6,
        },
        CategoryDefinition {
            id: CategoryId::new("wmi").expect("built-in category id"),
            name_key: "category.wmi.name",
            description_key: "category.wmi.description",
            sort_order: 7,
        },
        CategoryDefinition {
            id: CategoryId::new("update").expect("built-in category id"),
            name_key: "category.update.name",
            description_key: "category.update.description",
            sort_order: 8,
        },
        CategoryDefinition {
            id: CategoryId::new("task").expect("built-in category id"),
            name_key: "category.task.name",
            description_key: "category.task.description",
            sort_order: 9,
        },
        CategoryDefinition {
            id: CategoryId::new("security").expect("built-in category id"),
            name_key: "category.security.name",
            description_key: "category.security.description",
            sort_order: 10,
        },
    ]
}
