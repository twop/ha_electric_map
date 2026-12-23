//! JSON schema of the project file, generated from `model.rs`.

#[cfg(test)]
pub fn project_schema() -> String {
    let schema = schemars::schema_for!(crate::model::Project);
    crate::json_format::to_pretty(&serde_json::to_value(schema).expect("schema serializes"))
}

#[cfg(test)]
mod tests {
    const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/schema/project.schema.json");

    /// Run `UPDATE_SCHEMA=1 cargo test` after changing `model.rs`.
    #[test]
    fn schema_is_up_to_date() {
        let fresh = super::project_schema();
        if std::env::var_os("UPDATE_SCHEMA").is_some() {
            std::fs::write(PATH, &fresh).unwrap();
        }
        let committed = std::fs::read_to_string(PATH).unwrap_or_default();
        assert!(
            committed == fresh,
            "schema/project.schema.json is stale; run `UPDATE_SCHEMA=1 cargo test`"
        );
    }

    #[test]
    fn demo_round_trips() {
        let src = include_str!("../examples/demo-house.json");
        let p: crate::model::Project = serde_json::from_str(src).unwrap();
        let out = crate::io::project_to_json(&p);
        let back: crate::model::Project = serde_json::from_str(&out).unwrap();
        assert_eq!(p, back);
        assert_eq!(out, src, "demo file should be in canonical format");
    }

    /// Re-saves a hand-edited project in canonical format and prints problems:
    /// `FILE=my-house.local.json cargo test format_file -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn format_file() {
        let path = std::env::var("FILE").expect("set FILE=path/to/project.json");
        let src = std::fs::read_to_string(&path).unwrap();
        let p = crate::io::project_from_json(&src).unwrap();
        for problem in crate::validate::validate(&p) {
            println!("problem: {problem}");
        }
        std::fs::write(&path, crate::io::project_to_json(&p)).unwrap();
    }
}
