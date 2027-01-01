//! Hermes v1.0.8 parity and runtime tests for `ferrmes::stream_consumer` and
//! `ferrmes::media_extract`.

use std::{
    fs,
    future::Future,
    os::unix::fs::symlink,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

use ferrmes::{
    media_extract::{
        ExtractedImage, MediaItem, MediaPolicy, extract_images, extract_local_files, extract_media,
        filter_local_delivery_paths, filter_media_delivery_paths, has_pending_media_directive,
        is_project_env_basename, strip_image_tags_for_display, strip_media_directives_for_display,
        validate_media_delivery_path,
    },
    stream_consumer::{
        StreamAdapter, StreamConsumer, StreamConsumerConfig, StreamTransport, StreamingConfig,
        ThinkFilter, ends_with_partial_silence_marker, ensure_closed_code_fences,
        escape_code_fences_for_display, is_intentional_silence_response, is_partial_silence_marker,
        open_code_fence_span, platform_streaming_override, split_text_fence_aware,
        strip_trailing_silence_marker,
    },
};
use ferrmes_channels::{ChatKind, Recipient, SendError, SendResult, Sent, TextUnit};
use ferrmes_redact::{KnownSecrets, Redactor, Sureness};
use ferrmes_yaml::safe_load;
use serde::Deserialize;
use tempfile::TempDir;

// ── Oracle fixture schema ────────────────────────────────────────────────────

#[derive(Deserialize)]
struct OracleFixture {
    streaming_config: Vec<StreamingConfigCase>,
    fences: FencesOracle,
    think: Vec<ThinkCase>,
    silence: SilenceOracle,
    images_and_pending: ImagesAndPendingOracle,
    extract_media: Vec<ExtractMediaCase>,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "deserializes independent boolean oracle fields from Hermes StreamingConfig"
)]
#[derive(Deserialize)]
struct StreamingConfigCase {
    name: String,
    yaml: String,
    enabled: bool,
    transport: String,
    edit_interval: f64,
    buffer_threshold: usize,
    cursor: String,
    fresh_final_after_seconds: f64,
    globally_enabled: bool,
    enabled_for_none: bool,
    enabled_for_true: bool,
    enabled_for_false: bool,
}

#[derive(Deserialize)]
struct FencesOracle {
    ensure_closed: Vec<StringPair>,
    open_span: Vec<OpenSpanCase>,
    escape: Vec<StringPair>,
    split_fence_aware: Vec<SplitCase>,
}

#[derive(Deserialize)]
struct StringPair {
    input: String,
    expected: String,
}

#[derive(Deserialize)]
struct OpenSpanCase {
    text: String,
    upto: usize,
    expected: Option<[usize; 2]>,
}

#[derive(Deserialize)]
struct SplitCase {
    text: String,
    limit: usize,
    expected: Vec<String>,
}

#[derive(Deserialize)]
struct ThinkCase {
    name: String,
    deltas: Vec<String>,
    expected: String,
}

#[derive(Deserialize)]
struct SilenceOracle {
    cases: Vec<SilenceCase>,
}

#[derive(Deserialize)]
struct SilenceCase {
    input: String,
    intentional: bool,
    partial: bool,
    ends_partial: bool,
    strip_trailing: String,
}

#[derive(Deserialize)]
struct ImagesAndPendingOracle {
    extract_images: Vec<ExtractImagesCase>,
    strip_image_display: Vec<StringPair>,
    pending_directive: Vec<BoolCase>,
}

#[derive(Deserialize)]
struct ExtractImagesCase {
    input: String,
    images: Vec<(String, String)>,
    cleaned: String,
}

#[derive(Deserialize)]
struct BoolCase {
    input: String,
    expected: bool,
}

#[derive(Deserialize)]
struct ExtractMediaCase {
    name: String,
    input: String,
    items: Vec<(String, bool)>,
    cleaned: String,
    display_stripped: String,
}

fn load_oracle() -> OracleFixture {
    let raw = include_str!("gateway/hermes/stream_media_oracle.json");
    serde_json::from_str(raw).expect("valid oracle JSON")
}

// ── Oracle parity tests ──────────────────────────────────────────────────────

#[test]
fn hermes_oracle_streaming_config_parity() {
    let oracle = load_oracle();
    for case in &oracle.streaming_config {
        let yaml = if case.yaml.is_empty() {
            None
        } else {
            Some(safe_load(&case.yaml).expect("valid yaml"))
        };
        let cfg = StreamingConfig::from_yaml(yaml.as_ref());
        assert_eq!(cfg.enabled, case.enabled, "case {}", case.name);
        assert_eq!(cfg.transport.as_str(), case.transport, "case {}", case.name);
        assert!(
            (cfg.edit_interval - case.edit_interval).abs() < 1e-9,
            "case {}",
            case.name
        );
        assert_eq!(
            cfg.buffer_threshold, case.buffer_threshold,
            "case {}",
            case.name
        );
        assert_eq!(cfg.cursor, case.cursor, "case {}", case.name);
        assert!(
            (cfg.fresh_final_after_seconds - case.fresh_final_after_seconds).abs() < 1e-9,
            "case {}",
            case.name
        );
        assert_eq!(
            cfg.globally_enabled(),
            case.globally_enabled,
            "case {}",
            case.name
        );
        assert_eq!(
            cfg.enabled_for(None),
            case.enabled_for_none,
            "case {}",
            case.name
        );
        assert_eq!(
            cfg.enabled_for(Some(true)),
            case.enabled_for_true,
            "case {}",
            case.name
        );
        assert_eq!(
            cfg.enabled_for(Some(false)),
            case.enabled_for_false,
            "case {}",
            case.name
        );
    }

    // Without a word in config.yaml the gateway follows the main switch, except for an app of a
    // low display tier (`_platform_defaults` in gateway/display_config.py).
    for app in ["telegram", "discord", "slack", "matrix"] {
        assert_eq!(platform_streaming_override(None, app), None, "{app}");
    }
    for app in ["email", "sms", "signal"] {
        assert_eq!(platform_streaming_override(None, app), Some(false), "{app}");
    }

    let disabled_tg =
        safe_load("display:\n  platforms:\n    telegram:\n      streaming: false\n").expect("yaml");
    let cfg = StreamingConfig {
        enabled: true,
        ..StreamingConfig::default()
    };
    assert!(cfg.enabled_for_platform(None, "telegram"));
    assert!(!cfg.enabled_for_platform(Some(&disabled_tg), "telegram"));
}

#[test]
fn hermes_oracle_fences_parity() {
    let oracle = load_oracle();
    for case in &oracle.fences.ensure_closed {
        assert_eq!(
            ensure_closed_code_fences(&case.input),
            case.expected,
            "ensure_closed({:?})",
            case.input
        );
    }
    for case in &oracle.fences.open_span {
        let actual = open_code_fence_span(&case.text, case.upto).map(|(s, e)| [s, e]);
        assert_eq!(
            actual, case.expected,
            "open_span({:?}, {})",
            case.text, case.upto
        );
    }
    for case in &oracle.fences.escape {
        assert_eq!(
            escape_code_fences_for_display(&case.input),
            case.expected,
            "escape({:?})",
            case.input
        );
    }
    for case in &oracle.fences.split_fence_aware {
        assert_eq!(
            split_text_fence_aware(&case.text, case.limit),
            case.expected,
            "split_fence_aware({:?}, {})",
            case.text,
            case.limit
        );
    }
}

#[test]
fn hermes_oracle_think_filter_parity() {
    let oracle = load_oracle();
    for case in &oracle.think {
        let mut filter = ThinkFilter::new();
        let mut acc = String::new();
        for delta in &case.deltas {
            let boundary = acc.is_empty() || acc.ends_with('\n');
            acc.push_str(&filter.feed(delta, boundary));
        }
        acc.push_str(&filter.flush());
        assert_eq!(acc, case.expected, "think case {}", case.name);
    }
}

#[test]
fn hermes_oracle_silence_markers_parity() {
    let oracle = load_oracle();
    for case in &oracle.silence.cases {
        assert_eq!(
            is_intentional_silence_response(&case.input),
            case.intentional,
            "intentional({:?})",
            case.input
        );
        assert_eq!(
            is_partial_silence_marker(&case.input),
            case.partial,
            "partial({:?})",
            case.input
        );
        assert_eq!(
            ends_with_partial_silence_marker(&case.input),
            case.ends_partial,
            "ends_partial({:?})",
            case.input
        );
        assert_eq!(
            strip_trailing_silence_marker(&case.input),
            case.strip_trailing,
            "strip_trailing({:?})",
            case.input
        );
    }
}

#[test]
fn hermes_oracle_images_and_pending_parity() {
    let oracle = load_oracle();
    for case in &oracle.images_and_pending.extract_images {
        let (images, cleaned) = extract_images(&case.input);
        let expected_images: Vec<ExtractedImage> = case
            .images
            .iter()
            .map(|(url, alt)| ExtractedImage {
                url: url.clone(),
                alt: alt.clone(),
            })
            .collect();
        assert_eq!(images, expected_images, "extract_images({:?})", case.input);
        assert_eq!(cleaned, case.cleaned, "cleaned({:?})", case.input);
    }
    for case in &oracle.images_and_pending.strip_image_display {
        assert_eq!(
            strip_image_tags_for_display(&case.input),
            case.expected,
            "strip_image_display({:?})",
            case.input
        );
    }
    for case in &oracle.images_and_pending.pending_directive {
        assert_eq!(
            has_pending_media_directive(&case.input),
            case.expected,
            "pending_directive({:?})",
            case.input
        );
    }
}

#[test]
fn hermes_oracle_extract_media_parity() {
    let oracle = load_oracle();
    let tmp = TempDir::new().expect("tempdir");
    let policy = MediaPolicy {
        hermes_home: tmp.path().join(".hermes"),
        hermes_root: tmp.path().join(".hermes"),
        user_home: Some(tmp.path().to_path_buf()),
        ..MediaPolicy::default()
    };
    for case in &oracle.extract_media {
        let extracted = extract_media(&case.input, &policy);
        let expected_items: Vec<MediaItem> = case
            .items
            .iter()
            .map(|(path, is_voice)| MediaItem {
                path: path.clone(),
                is_voice: *is_voice,
            })
            .collect();
        assert_eq!(
            extracted.items, expected_items,
            "extract_media items ({})",
            case.name
        );
        assert_eq!(
            extracted.cleaned, case.cleaned,
            "extract_media cleaned ({})",
            case.name
        );
        assert_eq!(
            strip_media_directives_for_display(&case.input, &policy),
            case.display_stripped,
            "display_stripped ({})",
            case.name
        );
    }
}

// ── Outbound media security & filesystem policy tests ────────────────────────

#[test]
fn media_delivery_denylist_blocks_credentials_and_system_paths() {
    let tmp = TempDir::new().expect("tempdir");
    let home = tmp.path().join("userhome");
    let hermes_home = home.join(".hermes");
    let project = tmp.path().join("project");
    let cache_images = hermes_home.join("cache/images");
    fs::create_dir_all(home.join(".ssh")).expect("mkdir");
    fs::create_dir_all(home.join(".aws")).expect("mkdir");
    fs::create_dir_all(hermes_home.join("pairing")).expect("mkdir");
    fs::create_dir_all(&cache_images).expect("mkdir");
    fs::create_dir_all(&project).expect("mkdir");

    let ssh_key = home.join(".ssh/id_rsa");
    let aws_creds = home.join(".aws/credentials");
    let hermes_env = hermes_home.join(".env");
    let hermes_auth = hermes_home.join("auth.json");
    let hermes_state_wal = hermes_home.join("state.db-wal");
    let hermes_pairing = hermes_home.join("pairing/telegram.json");
    let project_env = project.join(".env");
    let project_env_local = project.join(".env.local");
    let env_in_cache = cache_images.join(".env");
    let symlink_to_env = cache_images.join("innocent.txt");
    let safe_cache_img = cache_images.join("chart.png");
    let safe_project_pdf = project.join("report.pdf");

    for p in [
        &ssh_key,
        &aws_creds,
        &hermes_env,
        &hermes_auth,
        &hermes_state_wal,
        &hermes_pairing,
        &project_env,
        &project_env_local,
        &env_in_cache,
        &safe_cache_img,
        &safe_project_pdf,
    ] {
        fs::write(p, b"data").expect("write");
    }
    symlink(&project_env, &symlink_to_env).expect("symlink");

    let policy = MediaPolicy {
        strict: false,
        trust_recent_files: true,
        trust_recent_seconds: 600.0,
        allow_dirs: vec![],
        hermes_home: hermes_home.clone(),
        hermes_root: hermes_home,
        user_home: Some(home.clone()),
        env_home: Some(home),
        real_home: None,
        media_delivery_enabled: true,
        docker_mounts: vec![],
        now_override: None,
    };

    // System & credential paths are always blocked.
    if PathBuf::from("/etc/passwd").is_file() {
        assert_eq!(validate_media_delivery_path("/etc/passwd", &policy), None);
    }
    if PathBuf::from("/proc/self/cmdline").is_file() {
        assert_eq!(
            validate_media_delivery_path("/proc/self/cmdline", &policy),
            None
        );
    }
    for denied in [
        &ssh_key,
        &aws_creds,
        &hermes_env,
        &hermes_auth,
        &hermes_state_wal,
        &hermes_pairing,
        &project_env,
        &project_env_local,
        &env_in_cache,
        &symlink_to_env,
    ] {
        assert_eq!(
            validate_media_delivery_path(&denied.to_string_lossy(), &policy),
            None,
            "expected denied: {}",
            denied.display()
        );
    }

    // Safe cache & regular non-strict workspace files are allowed.
    assert!(validate_media_delivery_path(&safe_cache_img.to_string_lossy(), &policy).is_some());
    assert!(validate_media_delivery_path(&safe_project_pdf.to_string_lossy(), &policy).is_some());

    // Unicode long-s casefold check (.env.ſtaging -> .env.staging).
    assert!(is_project_env_basename(".env.\u{017f}taging"));
    assert!(!is_project_env_basename(".env.example"));
}

#[test]
fn media_delivery_strict_mode_allow_dirs_and_recency() {
    let tmp = TempDir::new().expect("tempdir");
    let home = tmp.path().join("home");
    let hermes_home = home.join(".hermes");
    let cache_dir = hermes_home.join("cache/documents");
    let allowed_dir = tmp.path().join("exports");
    let outside_dir = tmp.path().join("outside");
    fs::create_dir_all(&cache_dir).expect("mkdir");
    fs::create_dir_all(&allowed_dir).expect("mkdir");
    fs::create_dir_all(&outside_dir).expect("mkdir");

    let cache_file = cache_dir.join("cached.pdf");
    let allowed_file = allowed_dir.join("allowed.pdf");
    let outside_file = outside_dir.join("report.pdf");
    fs::write(&cache_file, b"ok").expect("write");
    fs::write(&allowed_file, b"ok").expect("write");
    fs::write(&outside_file, b"ok").expect("write");

    // Simulate "now" being 1 hour after file creation so outside_file is "old".
    let one_hour_later = SystemTime::now() + Duration::from_secs(3600);
    let mut strict_policy = MediaPolicy {
        strict: true,
        trust_recent_files: true,
        trust_recent_seconds: 600.0,
        allow_dirs: vec![allowed_dir],
        hermes_home: hermes_home.clone(),
        hermes_root: hermes_home,
        user_home: Some(home.clone()),
        env_home: Some(home),
        real_home: None,
        media_delivery_enabled: true,
        docker_mounts: vec![],
        now_override: Some(one_hour_later),
    };

    // Cache and operator allow_dirs pass even when old.
    assert!(validate_media_delivery_path(&cache_file.to_string_lossy(), &strict_policy).is_some());
    assert!(
        validate_media_delivery_path(&allowed_file.to_string_lossy(), &strict_policy).is_some()
    );
    // Old outside file is blocked in strict mode.
    assert_eq!(
        validate_media_delivery_path(&outside_file.to_string_lossy(), &strict_policy),
        None
    );

    // Recent outside file is allowed when trust_recent_files is true.
    strict_policy.now_override = Some(SystemTime::now() + Duration::from_secs(10));
    assert!(
        validate_media_delivery_path(&outside_file.to_string_lossy(), &strict_policy).is_some()
    );

    // Recent outside file is blocked when trust_recent_files is false.
    strict_policy.trust_recent_files = false;
    assert_eq!(
        validate_media_delivery_path(&outside_file.to_string_lossy(), &strict_policy),
        None
    );

    // filter_media_delivery_paths records exact drop reasons.
    let (kept, dropped) = filter_media_delivery_paths(
        &[
            MediaItem {
                path: cache_file.to_string_lossy().into_owned(),
                is_voice: false,
            },
            MediaItem {
                path: outside_file.to_string_lossy().into_owned(),
                is_voice: false,
            },
            MediaItem {
                path: "/tmp/definitely_missing_ferrmes_file_9999.pdf".to_owned(),
                is_voice: false,
            },
        ],
        &strict_policy,
    );
    assert_eq!(kept.len(), 1);
    assert_eq!(dropped.len(), 2);
    assert_eq!(dropped[0].reason, "denied by the delivery policy");
    assert_eq!(dropped[1].reason, "not found on this host");
}

#[test]
fn media_policy_from_config_and_env_precedence_and_fail_safe() {
    let tmp = TempDir::new().expect("tempdir");
    let cfg = safe_load(
        "gateway:\n  strict: \"enabled\"\n  trust_recent_files: \"maybe\"\n  media_delivery_allow_dirs:\n    - /tmp/a\n    - /tmp/b\n",
    )
    .expect("yaml");
    let gw = cfg.get("gateway");

    // Unreadable config values fail safe: strict -> true, trust_recent_files -> false.
    let p = MediaPolicy::from_config_and_env(
        gw,
        |_| None,
        tmp.path().join(".hermes"),
        tmp.path().join(".hermes"),
        Some(tmp.path().to_path_buf()),
    );
    assert!(p.strict);
    assert!(!p.trust_recent_files);
    assert_eq!(
        p.allow_dirs,
        vec![PathBuf::from("/tmp/a"), PathBuf::from("/tmp/b")]
    );

    // Env overrides config.yaml.
    let p_env = MediaPolicy::from_config_and_env(
        gw,
        |key| match key {
            "HERMES_MEDIA_DELIVERY_STRICT" => Some("0".to_owned()),
            "HERMES_MEDIA_TRUST_RECENT_FILES" => Some("true".to_owned()),
            "HERMES_MEDIA_TRUST_RECENT_SECONDS" => Some("120".to_owned()),
            "HERMES_MEDIA_ALLOW_DIRS" => Some("/var/exports".to_owned()),
            _ => None,
        },
        tmp.path().join(".hermes"),
        tmp.path().join(".hermes"),
        Some(tmp.path().to_path_buf()),
    );
    assert!(!p_env.strict);
    assert!(p_env.trust_recent_files);
    assert!((p_env.recency_window_seconds() - 120.0).abs() < 1e-9);
    assert_eq!(p_env.allow_dirs, vec![PathBuf::from("/var/exports")]);
}

/// `_config_flag` and `apply_media_policy_env` of `gateway/media_policy.py` in Hermes: an empty variable leaves the switch to the settings, and
/// `trust_recent_files_seconds` of the settings wins over its variable.
#[test]
fn an_empty_variable_does_not_open_strict_delivery() {
    let policy = |settings: &str| {
        let settings = safe_load(settings).expect("yaml");
        let home = PathBuf::from("/nowhere");
        let variable = |name: &str| match name {
            "HERMES_MEDIA_DELIVERY_STRICT" => Some(String::new()),
            "HERMES_MEDIA_TRUST_RECENT_SECONDS" => Some("120".to_owned()),
            _ => None,
        };
        MediaPolicy::from_config_and_env(
            settings.get("gateway"),
            variable,
            home.clone(),
            home,
            None,
        )
    };
    let set = policy("gateway:\n  strict: true\n  trust_recent_files_seconds: 30\n");
    assert!(set.strict);
    assert!((set.recency_window_seconds() - 30.).abs() < 1e-9);
    let unset = policy("gateway: {}\n");
    assert!(!unset.strict);
    assert!((unset.recency_window_seconds() - 120.).abs() < 1e-9);
}

#[test]
fn extract_local_files_extensionless_and_docker_translation() {
    let tmp = TempDir::new().expect("tempdir");
    let workspace = tmp.path().join("workspace");
    fs::create_dir_all(&workspace).expect("mkdir");
    let report = workspace.join("summary.pdf");
    let caddyfile = workspace.join("my Caddyfile");
    let inline_csv = workspace.join("inline.csv");
    fs::write(&report, b"pdf").expect("write");
    fs::write(&caddyfile, b"caddy").expect("write");
    fs::write(&inline_csv, b"a,b\n1,2\n").expect("write");

    let policy = MediaPolicy {
        hermes_home: tmp.path().join(".hermes"),
        hermes_root: tmp.path().join(".hermes"),
        user_home: Some(tmp.path().to_path_buf()),
        docker_mounts: vec![
            // The longest path comes first, and it does not have the file.
            (tmp.path().join("other"), PathBuf::from("/workspace/deep")),
            (workspace.clone(), PathBuf::from("/workspace")),
        ],
        ..MediaPolicy::default()
    };

    // extract_local_files skips code spans and URLs, keeps existing bare paths.
    let text = format!(
        "Saved to {} and `{}`, see https://example.com/a.png and ./rel.png",
        report.display(),
        inline_csv.display()
    );
    let (paths, cleaned) = extract_local_files(&text, &policy);
    assert_eq!(paths, vec![report.to_string_lossy().into_owned()]);
    assert!(!cleaned.contains(&report.to_string_lossy().into_owned()));
    assert!(cleaned.contains(&inline_csv.to_string_lossy().into_owned()));
    assert_eq!(filter_local_delivery_paths(&paths, &policy).len(), 1);

    // Extensionless spaced MEDIA: path validates and extracts.
    let ext_msg = format!("Here: MEDIA:{} done", caddyfile.display());
    let extracted = extract_media(&ext_msg, &policy);
    assert_eq!(extracted.items.len(), 1);
    assert_eq!(extracted.cleaned, "Here:  done");

    // Validated inline-code MEDIA: tag extracts.
    let inline_msg = format!("Download `MEDIA:{}` now", inline_csv.display());
    let extracted_inline = extract_media(&inline_msg, &policy);
    assert_eq!(extracted_inline.items.len(), 1);

    // Docker container path translates to host path.
    let translated = validate_media_delivery_path("/workspace/summary.pdf", &policy)
        .expect("docker path should translate");
    assert_eq!(
        PathBuf::from(translated),
        fs::canonicalize(&report).expect("canon")
    );
    let deep = workspace.join("deep");
    fs::create_dir(&deep).expect("mkdir");
    fs::create_dir(tmp.path().join("other")).expect("mkdir");
    fs::write(deep.join("a.pdf"), b"pdf").expect("write");
    let of_the_shorter = validate_media_delivery_path("/workspace/deep/a.pdf", &policy);
    assert_eq!(
        of_the_shorter.map(PathBuf::from),
        fs::canonicalize(deep.join("a.pdf")).ok()
    );

    // `MEDIA_TAG_CLEANUP_RE`: a bracket ends the tag.
    let in_brackets = extract_media(&format!("[MEDIA:{}]", report.display()), &policy);
    assert_eq!(in_brackets.items.len(), 1);
}

// ── Mock StreamAdapter for StreamConsumer runtime tests ──────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
enum MockOp {
    Draft {
        draft_id: i64,
        text: String,
    },
    Send {
        text: String,
        notify: Option<bool>,
    },
    Edit {
        message_id: String,
        text: String,
        finalize: bool,
    },
    Delete {
        message_id: String,
    },
    NativeFrame {
        text: String,
        finalize: bool,
    },
}

struct MockState {
    ops: Vec<MockOp>,
    next_id: u64,
    edit_errors: Vec<SendError>,
    send_errors: Vec<SendError>,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "test double with independent transport capability toggles"
)]
struct MockAdapter {
    state: Mutex<MockState>,
    draft_supported: bool,
    native_supported: bool,
    supports_delete: bool,
    max_len: usize,
    prefers_fresh: Option<bool>,
    fallback_on_final_flood: bool,
    resend_on_empty_fallback: bool,
    unit: TextUnit,
}

impl MockAdapter {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(MockState {
                ops: Vec::new(),
                next_id: 1,
                edit_errors: Vec::new(),
                send_errors: Vec::new(),
            }),
            draft_supported: false,
            native_supported: false,
            supports_delete: true,
            max_len: 4096,
            prefers_fresh: None,
            fallback_on_final_flood: false,
            resend_on_empty_fallback: false,
            unit: TextUnit::Character,
        })
    }

    fn ops(&self) -> Vec<MockOp> {
        self.state.lock().expect("lock").ops.clone()
    }
}

impl StreamAdapter for MockAdapter {
    fn supports_draft_streaming(&self, _chat_id: &str, chat_type: ChatKind) -> bool {
        self.draft_supported && chat_type == ChatKind::Direct
    }

    fn send_draft(
        &self,
        _to: &Recipient,
        draft_id: i64,
        text: &str,
    ) -> impl Future<Output = SendResult> + Send {
        self.state.lock().expect("lock").ops.push(MockOp::Draft {
            draft_id,
            text: text.to_owned(),
        });
        std::future::ready(Ok(Sent::default()))
    }

    fn send(&self, to: &Recipient, text: &str) -> impl Future<Output = SendResult> + Send {
        let mut st = self.state.lock().expect("lock");
        if !st.send_errors.is_empty() {
            return std::future::ready(Err(st.send_errors.remove(0)));
        }
        let id = format!("msg-{}", st.next_id);
        st.next_id += 1;
        st.ops.push(MockOp::Send {
            text: text.to_owned(),
            notify: to.notify,
        });
        std::future::ready(Ok(Sent::new(id)))
    }

    fn edit_message(
        &self,
        _to: &Recipient,
        message_id: &str,
        text: &str,
        finalize: bool,
    ) -> impl Future<Output = SendResult> + Send {
        let mut st = self.state.lock().expect("lock");
        if !st.edit_errors.is_empty() {
            return std::future::ready(Err(st.edit_errors.remove(0)));
        }
        st.ops.push(MockOp::Edit {
            message_id: message_id.to_owned(),
            text: text.to_owned(),
            finalize,
        });
        std::future::ready(Ok(Sent::new(message_id)))
    }

    fn delete_message(
        &self,
        _chat_id: &str,
        message_id: &str,
    ) -> impl Future<Output = bool> + Send {
        self.state.lock().expect("lock").ops.push(MockOp::Delete {
            message_id: message_id.to_owned(),
        });
        std::future::ready(true)
    }

    fn supports_delete(&self) -> bool {
        self.supports_delete
    }

    fn text_unit(&self, _chat_id: &str) -> TextUnit {
        self.unit
    }

    fn max_message_length(&self, _chat_id: &str) -> usize {
        self.max_len
    }

    fn prefers_fresh_final_streaming(&self, _text: &str, _chat_id: &str) -> Option<bool> {
        self.prefers_fresh
    }

    fn fallback_on_final_edit_flood(&self) -> bool {
        self.fallback_on_final_flood
    }

    fn resend_final_on_empty_stream_fallback(&self) -> bool {
        self.resend_on_empty_fallback
    }

    fn supports_native_streaming(&self, _chat_type: ChatKind) -> bool {
        self.native_supported
    }

    fn send_stream_frame(
        &self,
        _chat_id: &str,
        text: &str,
        finalize: bool,
        _reply_to: Option<&str>,
        _turn_id: &str,
    ) -> impl Future<Output = bool> + Send {
        self.state
            .lock()
            .expect("lock")
            .ops
            .push(MockOp::NativeFrame {
                text: text.to_owned(),
                finalize,
            });
        std::future::ready(true)
    }
}

fn test_policy() -> MediaPolicy {
    MediaPolicy {
        hermes_home: PathBuf::from("/tmp/ferrmes-stream-test-home"),
        hermes_root: PathBuf::from("/tmp/ferrmes-stream-test-home"),
        user_home: Some(PathBuf::from("/tmp")),
        ..MediaPolicy::default()
    }
}

// ── StreamConsumer runtime tests ─────────────────────────────────────────────

#[tokio::test(start_paused = true)]
async fn dm_draft_streaming_uses_send_draft_and_final_send_with_segment_bump() {
    let mut adapter_raw = Arc::try_unwrap(MockAdapter::new()).ok().expect("unique");
    adapter_raw.draft_supported = true;
    let adapter = Arc::new(adapter_raw);

    let cfg = StreamConsumerConfig {
        transport: StreamTransport::Auto,
        chat_type: ChatKind::Direct,
        edit_interval: 0.8,
        ..StreamConsumerConfig::default()
    };
    let (consumer, handle) = StreamConsumer::new(
        Arc::clone(&adapter),
        Recipient::chat("dm-1"),
        cfg,
        Arc::new(Redactor::new(true)),
        Arc::new(KnownSecrets::new()),
        test_policy(),
    );
    let task = tokio::spawn(consumer.run());

    handle.on_delta("First segment text here");
    tokio::time::advance(Duration::from_millis(100)).await;
    handle.on_segment_break();
    tokio::time::advance(Duration::from_millis(100)).await;
    handle.on_delta("Second segment reply");
    for _ in 0..20 {
        tokio::time::advance(Duration::from_millis(50)).await;
    }
    handle.finish(Some("Second segment reply".to_owned()));

    let outcome = task.await.expect("join");
    assert!(outcome.final_response_sent);
    assert!(outcome.final_content_delivered);
    assert_eq!(
        outcome.delivered_final_matches("Second segment reply"),
        Some(true)
    );

    let ops = adapter.ops();
    let draft_ids: Vec<i64> = ops
        .iter()
        .filter_map(|op| match op {
            MockOp::Draft { draft_id, .. } => Some(*draft_id),
            _ => None,
        })
        .collect();
    assert!(
        draft_ids.len() >= 2,
        "expected draft frames across both segments: {ops:?}"
    );
    assert_ne!(
        draft_ids[0],
        *draft_ids.last().expect("last"),
        "draft_id must bump across segment break"
    );
    assert!(ops.iter().any(|op| matches!(
        op,
        MockOp::Send { text, notify: Some(true) } if text == "Second segment reply"
    )));
}

#[tokio::test(start_paused = true)]
async fn progressive_edit_redacts_secrets_even_when_redactor_disabled() {
    let adapter = MockAdapter::new();
    let known = Arc::new(KnownSecrets::new());
    known.add_vault_value("MyUltraSecretVaultPass99");
    known.publish(
        "test-source",
        &[("DB_PASSWORD", "PublishedSecretPass42")],
        Sureness::Password,
    );

    // Redactor::new(false) simulates security.redact_secrets: false; egress MUST still redact!
    let cfg = StreamConsumerConfig {
        transport: StreamTransport::Edit,
        chat_type: ChatKind::Group,
        edit_interval: 0.8,
        buffer_threshold: 10,
        ..StreamConsumerConfig::default()
    };
    let (consumer, handle) = StreamConsumer::new(
        Arc::clone(&adapter),
        Recipient::chat("grp-1"),
        cfg,
        Arc::new(Redactor::new(false)),
        Arc::clone(&known),
        test_policy(),
    );
    let task = tokio::spawn(consumer.run());

    let fake_key = ["sk-proj-", "ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890abcdef"].concat();
    handle.on_delta("Here is key: ");
    tokio::time::advance(Duration::from_millis(100)).await;
    handle.on_delta(&fake_key[..12]);
    tokio::time::advance(Duration::from_millis(900)).await;
    handle.on_delta(&fake_key[12..]);
    handle.on_delta(" and vault MyUltraSecretVaultPass99 and PublishedSecretPass42 done");
    tokio::time::advance(Duration::from_millis(900)).await;
    handle.finish(None);

    let outcome = task.await.expect("join");
    assert!(outcome.final_response_sent);
    assert!(outcome.final_content_delivered);

    let ops = adapter.ops();
    assert_ne!(ops, Vec::<MockOp>::new());
    for op in &ops {
        let (MockOp::Send { text, .. } | MockOp::Edit { text, .. }) = op else {
            continue;
        };
        assert!(!text.contains(&fake_key), "API key leaked in frame: {text}");
        assert!(
            !text.contains("MyUltraSecretVaultPass99"),
            "Known vault secret leaked in frame: {text}"
        );
        assert!(
            !text.contains("PublishedSecretPass42"),
            "Known source secret leaked in frame: {text}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn progressive_edit_closes_code_fences_and_filters_think_blocks() {
    let adapter = MockAdapter::new();
    let cfg = StreamConsumerConfig {
        transport: StreamTransport::Edit,
        chat_type: ChatKind::Group,
        edit_interval: 0.5,
        buffer_threshold: 8,
        ..StreamConsumerConfig::default()
    };
    let (consumer, handle) = StreamConsumer::new(
        Arc::clone(&adapter),
        Recipient::chat("grp-2"),
        cfg,
        Arc::new(Redactor::new(true)),
        Arc::new(KnownSecrets::new()),
        test_policy(),
    );
    let task = tokio::spawn(consumer.run());

    handle.on_delta("<th");
    handle.on_delta("ink>internal reasoning</think>```python\nprint(1)");
    tokio::time::advance(Duration::from_millis(600)).await;
    handle.on_delta("\nprint(2)\n```");
    tokio::time::advance(Duration::from_millis(600)).await;
    handle.finish(None);

    let outcome = task.await.expect("join");
    assert!(outcome.final_response_sent);
    let ops = adapter.ops();
    assert!(ops.iter().all(|op| match op {
        MockOp::Send { text, .. } | MockOp::Edit { text, .. } =>
            !text.contains("internal reasoning") && text.matches("```").count() % 2 == 0,
        _ => true,
    }));
}

#[tokio::test(start_paused = true)]
async fn flood_backoff_enters_fallback_and_delivers_unseen_tail_without_duplication() {
    let mut adapter_raw = Arc::try_unwrap(MockAdapter::new()).ok().expect("unique");
    adapter_raw.fallback_on_final_flood = true;
    {
        let mut st = adapter_raw.state.lock().expect("lock");
        let mut flood = SendError::new("Flood control exceeded: retry after 2");
        flood.retry_after = Some(Duration::from_secs(2));
        st.edit_errors.push(flood);
    }
    let adapter = Arc::new(adapter_raw);
    let cfg = StreamConsumerConfig {
        transport: StreamTransport::Edit,
        chat_type: ChatKind::Group,
        edit_interval: 0.5,
        buffer_threshold: 5,
        ..StreamConsumerConfig::default()
    };
    let (consumer, handle) = StreamConsumer::new(
        Arc::clone(&adapter),
        Recipient::chat("grp-flood"),
        cfg,
        Arc::new(Redactor::new(true)),
        Arc::new(KnownSecrets::new()),
        test_policy(),
    );
    let task = tokio::spawn(consumer.run());

    handle.on_delta("Hello world ");
    tokio::time::advance(Duration::from_millis(100)).await;
    handle.on_delta("more words after flood.");
    handle.finish(Some("Hello world more words after flood.".to_owned()));

    let outcome = task.await.expect("join");
    assert!(outcome.final_content_delivered);
    assert_eq!(
        outcome.delivered_final_matches("Hello world more words after flood."),
        Some(true)
    );
    let sends: Vec<String> = adapter
        .ops()
        .into_iter()
        .filter_map(|op| match op {
            MockOp::Send { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(sends.len(), 2, "initial preview + unseen tail: {sends:?}");
    assert_eq!(sends[1], "more words after flood.");
}

#[tokio::test(start_paused = true)]
async fn fresh_final_replaces_long_lived_preview_and_deletes_old_message() {
    let adapter = MockAdapter::new();
    let cfg = StreamConsumerConfig {
        transport: StreamTransport::Edit,
        chat_type: ChatKind::Direct,
        edit_interval: 0.5,
        buffer_threshold: 5,
        fresh_final_after_seconds: 5.0,
        ..StreamConsumerConfig::default()
    };
    let (consumer, handle) = StreamConsumer::new(
        Arc::clone(&adapter),
        Recipient::chat("dm-fresh"),
        cfg,
        Arc::new(Redactor::new(true)),
        Arc::new(KnownSecrets::new()),
        test_policy(),
    );
    let task = tokio::spawn(consumer.run());

    handle.on_delta("Initial preview text");
    tokio::time::advance(Duration::from_millis(100)).await;
    // Advance past fresh_final_after_seconds (5s).
    tokio::time::advance(Duration::from_secs(6)).await;
    handle.on_delta(" completed answer.");
    handle.finish(Some("Initial preview text completed answer.".to_owned()));

    let outcome = task.await.expect("join");
    assert!(outcome.final_response_sent);
    assert_eq!(
        outcome.delivered_final_matches("Initial preview text completed answer."),
        Some(true)
    );
    let ops = adapter.ops();
    assert!(ops.iter().any(|op| matches!(
        op,
        MockOp::Delete { message_id } if message_id == "msg-1"
    )));
    assert!(ops.iter().any(|op| matches!(
        op,
        MockOp::Send { text, notify: Some(true) } if text == "Initial preview text completed answer."
    )));
}

#[tokio::test(start_paused = true)]
async fn approval_boundary_closes_native_stream_cleanly() {
    let mut adapter_raw = Arc::try_unwrap(MockAdapter::new()).ok().expect("unique");
    adapter_raw.native_supported = true;
    let adapter = Arc::new(adapter_raw);

    let cfg = StreamConsumerConfig {
        transport: StreamTransport::Auto,
        chat_type: ChatKind::Direct,
        ..StreamConsumerConfig::default()
    };
    let (consumer, handle) = StreamConsumer::new(
        Arc::clone(&adapter),
        Recipient::chat("native-1"),
        cfg,
        Arc::new(Redactor::new(true)),
        Arc::new(KnownSecrets::new()),
        test_policy(),
    );
    let task = tokio::spawn(consumer.run());

    tokio::time::advance(Duration::from_millis(100)).await;
    handle.on_delta("Running dangerous tool...");
    tokio::time::advance(Duration::from_millis(100)).await;
    let boundary_rx = handle.close_for_approval_prompt(None, "Approval", false);
    tokio::time::advance(Duration::from_millis(100)).await;
    assert!(boundary_rx.await.expect("boundary resolved"));

    // Post-approval output goes via buffered send() at finish.
    handle.on_delta("Command approved and finished.");
    handle.finish(Some("Command approved and finished.".to_owned()));

    let outcome = task.await.expect("join");
    assert!(outcome.final_response_sent);
    let ops = adapter.ops();
    assert!(
        ops.iter()
            .any(|op| matches!(op, MockOp::NativeFrame { finalize: true, .. }))
    );
    assert!(ops.iter().any(|op| matches!(
        op,
        MockOp::Send { text, notify: Some(true) } if text == "Command approved and finished."
    )));
}

#[tokio::test(start_paused = true)]
async fn silence_marker_retracts_preview_and_leaves_final_flags_false() {
    let adapter = MockAdapter::new();
    let cfg = StreamConsumerConfig {
        transport: StreamTransport::Edit,
        chat_type: ChatKind::Group,
        ..StreamConsumerConfig::default()
    };
    let (consumer, handle) = StreamConsumer::new(
        Arc::clone(&adapter),
        Recipient::chat("grp-silent"),
        cfg,
        Arc::new(Redactor::new(true)),
        Arc::new(KnownSecrets::new()),
        test_policy(),
    );
    let task = tokio::spawn(consumer.run());

    handle.on_delta("NO");
    tokio::time::advance(Duration::from_millis(100)).await;
    handle.on_delta("_REPLY");
    handle.finish(Some("NO_REPLY".to_owned()));

    let outcome = task.await.expect("join");
    assert!(!outcome.already_sent);
    assert!(!outcome.final_response_sent);
    assert!(!outcome.final_content_delivered);
    // Partial "NO" was held back so nothing was ever sent.
    assert_eq!(adapter.ops(), Vec::<MockOp>::new());
}

#[tokio::test(start_paused = true)]
async fn reconciliation_detects_stale_final_and_prefers_fresh_false_blocks_replacement() {
    let mut adapter_raw = Arc::try_unwrap(MockAdapter::new()).ok().expect("unique");
    adapter_raw.prefers_fresh = Some(false);
    let adapter = Arc::new(adapter_raw);

    let cfg = StreamConsumerConfig {
        transport: StreamTransport::Edit,
        chat_type: ChatKind::Direct,
        edit_interval: 0.5,
        buffer_threshold: 5,
        fresh_final_after_seconds: 1.0,
        ..StreamConsumerConfig::default()
    };
    let (consumer, handle) = StreamConsumer::new(
        Arc::clone(&adapter),
        Recipient::chat("dm-no-fresh"),
        cfg,
        Arc::new(Redactor::new(true)),
        Arc::new(KnownSecrets::new()),
        test_policy(),
    );
    let task = tokio::spawn(consumer.run());

    handle.on_delta("Streamed answer");
    for _ in 0..40 {
        tokio::time::advance(Duration::from_millis(50)).await;
    }
    handle.finish(None);

    let outcome = task.await.expect("join");
    assert!(outcome.final_response_sent);
    assert_eq!(
        outcome.delivered_final_matches("Streamed answer"),
        Some(true)
    );
    assert_eq!(
        outcome.delivered_final_matches("Different post-processed answer"),
        Some(false)
    );
    assert!(outcome.has_durably_delivered_text("Streamed answer"));
    // prefers_fresh_final_streaming == Some(false) kept edit-in-place and deleted nothing.
    assert!(
        !adapter
            .ops()
            .iter()
            .any(|op| matches!(op, MockOp::Delete { .. }))
    );
}

#[tokio::test(start_paused = true)]
async fn overflow_split_seals_heads_without_duplicating_or_losing_text() {
    let mut adapter_raw = Arc::try_unwrap(MockAdapter::new()).ok().expect("unique");
    adapter_raw.max_len = 620;
    let adapter = Arc::new(adapter_raw);

    let cfg = StreamConsumerConfig {
        transport: StreamTransport::Edit,
        chat_type: ChatKind::Group,
        edit_interval: 0.2,
        buffer_threshold: 10,
        ..StreamConsumerConfig::default()
    };
    let (consumer, handle) = StreamConsumer::new(
        Arc::clone(&adapter),
        Recipient::chat("grp-overflow"),
        cfg,
        Arc::new(Redactor::new(true)),
        Arc::new(KnownSecrets::new()),
        test_policy(),
    );
    let task = tokio::spawn(consumer.run());

    let line = "0123456789abcdef0123456789abcdef0123456789abcdef\n";
    let full = line.repeat(16); // ~784 chars > safe_limit (518)
    handle.on_delta(&full);
    handle.finish(Some(full.clone()));

    let outcome = task.await.expect("join");
    assert!(outcome.final_response_sent);
    assert!(outcome.final_content_delivered);
    assert_eq!(outcome.delivered_final_matches(&full), Some(true));
    let send_count = adapter
        .ops()
        .iter()
        .filter(|op| matches!(op, MockOp::Send { .. }))
        .count();
    assert!(send_count >= 2, "expected overflow split into >=2 messages");
}

/// Telegram counts an emoji as two (`message_len_fn` of its adapter in Hermes), so no part is longer than it takes.
#[tokio::test(start_paused = true)]
async fn a_stream_splits_in_the_units_of_the_platform() {
    let mut adapter = Arc::try_unwrap(MockAdapter::new()).ok().expect("unique");
    adapter.max_len = 620;
    adapter.unit = TextUnit::Utf16;
    let adapter = Arc::new(adapter);
    let cfg = StreamConsumerConfig {
        transport: StreamTransport::Edit,
        chat_type: ChatKind::Group,
        edit_interval: 0.2,
        buffer_threshold: 10,
        ..StreamConsumerConfig::default()
    };
    let (consumer, handle) = StreamConsumer::new(
        Arc::clone(&adapter),
        Recipient::chat("1"),
        cfg,
        Arc::new(Redactor::new(true)),
        Arc::new(KnownSecrets::new()),
        test_policy(),
    );
    let task = tokio::spawn(consumer.run());
    // 500 characters, and 1000 units.
    let full = "\u{1f600}".repeat(500);
    handle.on_delta(&full);
    handle.finish(Some(full.clone()));
    assert!(task.await.expect("join").final_content_delivered);
    let mut emojis = 0;
    for op in adapter.ops() {
        let MockOp::Send { text, .. } = op else {
            continue;
        };
        assert!(text.encode_utf16().count() <= 620, "{text}");
        emojis += text.matches('\u{1f600}').count();
    }
    assert_eq!(emojis, 500);
}

/// `_on_cancelled` of Hermes: a stream that ends too late still shows what came, and says so. Each new message with a
/// text of the model closes the list of tool calls above it (`on_new_message`).
#[tokio::test(start_paused = true)]
async fn a_cancelled_stream_shows_its_last_text() {
    let adapter = MockAdapter::new();
    let cfg = StreamConsumerConfig {
        transport: StreamTransport::Edit,
        chat_type: ChatKind::Group,
        edit_interval: 10.,
        buffer_threshold: 1000,
        cursor: String::new(),
        ..StreamConsumerConfig::default()
    };
    let (consumer, handle) = StreamConsumer::new(
        Arc::clone(&adapter),
        Recipient::chat("1"),
        cfg,
        Arc::new(Redactor::new(true)),
        Arc::new(KnownSecrets::new()),
        test_policy(),
    );
    let heard = Arc::new(Mutex::new(0));
    let hear = Arc::clone(&heard);
    let consumer = consumer.with_on_new_message(move || *hear.lock().expect("lock") += 1);
    let task = tokio::spawn(consumer.run());
    handle.on_delta("The first words");
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(adapter.ops().len(), 1);
    handle.on_delta(" and the last");
    tokio::time::sleep(Duration::from_millis(100)).await;
    handle.cancel();
    let outcome = task.await.expect("join");
    let last = adapter.ops().pop();
    assert!(
        matches!(&last, Some(MockOp::Edit { text, finalize: true, .. }) if text == "The first words and the last"),
        "{last:?}"
    );
    assert!(outcome.final_content_delivered);
    assert_eq!(*heard.lock().expect("lock"), 1);
}
