//! test-intent: behavior
//! These are actual CLI reads on a synthetic custom catalog, with no managed
//! binary or controller. The three engines deliberately have the same name.
use lurker_core_contract::active_profile_reference::{
    ActiveProfileReference, ActiveProfileReferenceRevision, ActiveProfileReferenceState,
};
use lurker_core_contract::identity::EngineId;
use lurker_core_contract::profile_document_identity::ProfileId;
use serde_json::Value;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const ENGINES: [(&str, &str, &str); 3] = [
    ("mihomo", "yaml", "# mihomo fixture\nmode: direct\n"),
    ("concord", "yaml", "# concord fixture\nmode: rule\n"),
    (
        "sing-box",
        "json",
        "{\"log\":{\"level\":\"warn\"},\"outbounds\":[]}\n",
    ),
];

struct Fixture {
    _home: tempfile::TempDir,
    home: PathBuf,
    root: PathBuf,
    reference: Vec<u8>,
}
impl Fixture {
    fn new(engine: Option<&str>) -> anyhow::Result<Self> {
        let home = tempfile::tempdir()?;
        let path = home.path().canonicalize()?;
        let root = path.join("synthetic catalog");
        for (id, ext, content) in ENGINES {
            let directory = root.join("engines").join(id);
            fs::create_dir_all(&directory)?;
            for name in ["office".to_owned(), format!("only-{id}")] {
                fs::write(directory.join(format!("{name}.{ext}")), content)?;
            }
        }
        let revision = ActiveProfileReferenceRevision::new(7);
        let state = match engine {
            Some(id) => ActiveProfileReferenceState::Selected(ActiveProfileReference::new(
                EngineId::new(id)?,
                ProfileId::new("office")?,
                revision,
            )),
            None => ActiveProfileReferenceState::Unselected { revision },
        };
        let reference = serde_json::to_vec(
            &serde_json::json!({"schema_version":1,"selection":state,"legacy_migration":{"state":"explicit_selection"}}),
        )?;
        fs::write(root.join("active-profile-reference.json"), &reference)?;
        Ok(Self {
            _home: home,
            home: path,
            root,
            reference,
        })
    }
    fn run(&self, args: &[&str]) -> anyhow::Result<Output> {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_infiltrator"));
        cmd.arg("profile")
            .args(args)
            .current_dir(&self.home)
            .stdin(Stdio::null())
            .env_clear();
        for key in [
            "MIHOMO_HOME",
            "HOME",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_CACHE_HOME",
            "XDG_STATE_HOME",
            "XDG_RUNTIME_DIR",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "TMP",
            "TEMP",
            "TMPDIR",
        ] {
            cmd.env(key, &self.home);
        }
        #[cfg(windows)]
        if let Some(sys) = env::var_os("SystemRoot") {
            cmd.env("SystemRoot", sys);
        }
        Ok(cmd.env("INFILTRATOR_CONFIGS_DIR", &self.root).output()?)
    }
    fn text(&self, args: &[&str]) -> anyhow::Result<String> {
        let out = self.run(args)?;
        assert!(out.status.success(), "{args:?}: {out:?}");
        Ok(String::from_utf8(out.stdout)?)
    }
    fn denied(&self, args: &[&str], reason: &str) -> anyhow::Result<()> {
        let out = self.run(args)?;
        assert!(
            !out.status.success() && out.stdout.is_empty(),
            "{args:?}: {out:?}"
        );
        assert!(
            String::from_utf8(out.stderr)?.contains(reason),
            "missing {reason} for {args:?}"
        );
        Ok(())
    }
    fn unchanged(&self) -> anyhow::Result<()> {
        assert_eq!(
            fs::read(self.root.join("active-profile-reference.json"))?,
            self.reference
        );
        for (id, ext, content) in ENGINES {
            let dir = self.root.join("engines").join(id);
            for name in ["office".to_owned(), format!("only-{id}")] {
                assert_eq!(
                    fs::read(dir.join(format!("{name}.{ext}")))?,
                    content.as_bytes()
                );
            }
        }
        Ok(())
    }
}

fn selected(id: &str) -> anyhow::Result<()> {
    let f = Fixture::new(Some(id))?;
    let (_, ext, content) = ENGINES.iter().find(|e| e.0 == id).unwrap();
    let path = f
        .root
        .join("engines")
        .join(id)
        .join(format!("office.{ext}"));
    let rows: Vec<Value> = serde_json::from_str(&f.text(&["list", "--json"])?)?;
    assert_eq!(rows.len(), 2);
    let office = rows.iter().find(|r| r["name"] == "office").unwrap();
    assert_eq!(office["active"], true, "wrong active owner: {rows:?}");
    assert_eq!(Path::new(office["path"].as_str().unwrap()), path);
    assert!(
        rows.iter()
            .any(|r| r["name"] == format!("only-{id}") && r["active"] == false)
    );
    for args in [&["show"][..], &["show", "office"][..]] {
        assert_eq!(f.text(args)?.trim_end(), content.trim_end());
    }
    let current = f.text(&["current"])?;
    assert_eq!(
        current.lines().collect::<Vec<_>>(),
        [
            format!("current engine: {id}"),
            "current profile: office".into(),
            format!("config path: {}", path.display())
        ]
    );
    let foreign = if id == "mihomo" {
        "only-sing-box"
    } else {
        "only-mihomo"
    };
    let refused = f.run(&["show", foreign])?;
    assert!(!refused.status.success() && refused.stdout.is_empty());
    f.unchanged()
}

#[test]
fn mihomo_reads_its_native_yaml() -> anyhow::Result<()> {
    selected("mihomo")
}
#[test]
fn concord_reads_its_own_native_yaml() -> anyhow::Result<()> {
    selected("concord")
}
#[test]
fn sing_box_reads_its_own_native_json() -> anyhow::Result<()> {
    selected("sing-box")
}
#[test]
fn unknown_engine_cannot_fall_back_to_same_name_mihomo() -> anyhow::Result<()> {
    let f = Fixture::new(Some("unregistered-core"))?;
    for args in [
        &["list", "--json"][..],
        &["show", "office"][..],
        &["show"][..],
        &["current"][..],
    ] {
        f.denied(args, "unregistered-core")?;
    }
    f.unchanged()
}
#[test]
fn unselected_catalog_keeps_legacy_browsing_without_guessing_current() -> anyhow::Result<()> {
    let f = Fixture::new(None)?;
    let rows: Vec<Value> = serde_json::from_str(&f.text(&["list", "--json"])?)?;
    assert!(rows.iter().any(|r| r["name"] == "only-mihomo"));
    assert!(rows.iter().all(|r| r["active"] == false));
    assert_eq!(
        f.text(&["show", "office"])?.trim_end(),
        ENGINES[0].2.trim_end()
    );
    for args in [&["current"][..], &["show"][..]] {
        f.denied(args, "no product-wide active profile")?;
    }
    f.unchanged()
}
