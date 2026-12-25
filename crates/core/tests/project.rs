use mcdev_core::{
    id,
    project::{WRAPPER, inspect, scan},
};
use std::{fs, path::PathBuf};
struct Tree(PathBuf);
impl Tree {
    fn new() -> Self {
        let path = std::env::temp_dir().join(id("mcdev-project"));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn put(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap()
    }
}
impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn kotlin_loom_and_nested_paths() {
    let t = Tree::new();
    t.put(
        "settings.gradle.kts",
        "include(\n \":platform:fabric\", \":platform:forge\"\n)\n",
    );
    t.put(
        "gradle/libs.versions.toml",
        "[versions]\nminecraft = '1.21.1'\n",
    );
    t.put(
        "platform/fabric/build.gradle.kts",
        r#"architectury { platformSetupLoomIde(); fabric() }
    loom { runs { register("client") { client() } } }"#,
    );
    t.put(
        "platform/forge/build.gradle",
        "architectury { platformSetupLoomIde(); forge() }",
    );
    t.put(WRAPPER, "");
    let all = scan(&t.0).unwrap();
    assert_eq!(all.len(), 3);
    assert_eq!(all[1].loader, "fabric");
    assert_eq!(all[2].loader, "forge");
    assert_eq!(all[1].minecraft.as_deref(), Some("1.21.1"));
    assert!(all[1].wrapper);
    assert!(!all[1].resolve("client").unwrap().guessed);
    assert_eq!(
        all[2].resolve("client").unwrap().task,
        ":platform:forge:runClient"
    );
    assert!(all[2].resolve("client").unwrap().guessed);
}
#[test]
fn legacyforge_has_priority_and_comments_are_inert() {
    let t = Tree::new();
    t.put(
        "build.gradle",
        r#"// id 'fabric-loom'
      /* runs { ghost {} } */
      plugins { id 'net.neoforged.moddev.legacyforge' }
      minecraft { runs { client { client() } configureEach { tasks {} } } }"#,
    );
    t.put("src/main/resources/fabric.mod.json", "{}");
    let p = inspect(&t.0).unwrap();
    assert_eq!(p.loader, "forge");
    assert!(p.resolve("runGhost").is_err());
    assert!(p.resolve("runConfigureEach").is_err());
    assert!(!p.resolve("client").unwrap().guessed);
}
#[test]
fn source_changes_not_runtime_files_affect_revision() {
    let t = Tree::new();
    t.put("build.gradle", "plugins { id 'net.neoforged.moddev' }");
    t.put("src/main/java/run/Example.java", "public class Example {}");
    let p = inspect(&t.0).unwrap();
    let a = p.revision().unwrap();
    t.put("run/logs/latest.log", "runtime");
    t.put("build/classes/Out.class", "class");
    assert_eq!(p.revision().unwrap(), a);
    t.put(
        "src/main/java/run/Example.java",
        "public class Example { int value; }",
    );
    assert_ne!(p.revision().unwrap(), a);
}

#[test]
fn input_cannot_select_another_modules_task() {
    let t = Tree::new();
    t.put("build.gradle", "plugins { id 'fabric-loom' }");
    let p = inspect(&t.0).unwrap();
    assert!(p.resolve(":other:runClient").is_err());
    assert!(p.resolve("runClient --refresh-dependencies").is_err());
}
