//! The signs that Hermes knows.

/// The signs of Hermes, and what follows them. A pattern starts with at least two letters that never change, which a
/// quick search looks for.
pub(super) const KNOWN: [&str; 63] = [
    // Some keys have dots between their parts. A key does not end with a dot, and has never two of them: `...` is
    // in the middle of a hidden key.
    r"sk-[A-Za-z0-9_-](?:\.?[A-Za-z0-9_-]){9,}",
    r"ctx7sk-[A-Za-z0-9_-]{10,}",            // Context7
    r"ghp_[A-Za-z0-9]{10,}",                 // GitHub: classic token of a person
    r"github_pat_[A-Za-z0-9_]{10,}",         // GitHub: token of a person
    r"gho_[A-Za-z0-9]{10,}",                 // GitHub: OAuth
    r"ghu_[A-Za-z0-9]{10,}",                 // GitHub: user of an app
    r"ghs_[A-Za-z0-9]{10,}",                 // GitHub: server of an app
    r"ghr_[A-Za-z0-9]{10,}",                 // GitHub: refresh token
    r"xapp-\d+-[A-Za-z0-9-]{10,}",           // Slack: app
    r"xox[baprs]-[A-Za-z0-9-]{10,}",         // Slack: bot, app or user
    r"AIza[A-Za-z0-9_-]{30,}",               // Google: API
    r"GOCSPX-[A-Za-z0-9_-]{8,}",             // Google: OAuth client
    r"ya29\.(?:[a-z]\.)?[A-Za-z0-9_-]{20,}", // Google: OAuth access token
    r"AQ\.[A-Za-z0-9_-]{40,}",               // Google: Gemini
    r"1//0[A-Za-z0-9_-]{20,}",               // Google: OAuth refresh token
    r"pplx-[A-Za-z0-9]{10,}",                // Perplexity
    r"fal_[A-Za-z0-9_-]{10,}",               // Fal.ai
    r"fc-[A-Za-z0-9]{10,}",                  // Firecrawl
    r"bb_live_[A-Za-z0-9_-]{10,}",           // BrowserBase
    r"gAAAA[A-Za-z0-9_=-]{20,}",             // Codex
    r"AKIA[A-Z0-9]{16}",                     // AWS
    r"sk_live_[A-Za-z0-9]{10,}",             // Stripe
    r"sk_test_[A-Za-z0-9]{10,}",             // Stripe: tests
    r"rk_live_[A-Za-z0-9]{10,}",             // Stripe: limited key
    // SendGrid. The first part alone is a key too, but not if it reads as a name or a call in a program.
    concat!(
        r"SG\.(?:[A-Za-z0-9_-]{22,}\.[A-Za-z0-9_-]{10,}|(?![a-z0-9_]{22,}(?![A-Za-z0-9_-]))",
        r"(?![A-Z0-9_]{22,}(?![A-Za-z0-9_-]))[A-Za-z0-9_-]{22,}(?!\())"
    ),
    r"hf_[A-Za-z0-9]{10,}",                             // Hugging Face
    r"r8_[A-Za-z0-9]{10,}",                             // Replicate
    r"npm_[A-Za-z0-9]{10,}",                            // npm
    r"pypi-[A-Za-z0-9_-]{10,}",                         // PyPI
    r"dop_v1_[A-Za-z0-9]{10,}",                         // DigitalOcean: token of a person
    r"doo_v1_[A-Za-z0-9]{10,}",                         // DigitalOcean: OAuth
    r"am_(?:org_)?[A-Za-z0-9]{20,}",                    // AgentMail
    r"sk_[A-Za-z0-9_]{10,}",                            // ElevenLabs
    r"tvly-(?:[A-Za-z0-9]{1,8}-){0,3}[A-Za-z0-9]{10,}", // Tavily
    r"exa_[A-Za-z0-9]{10,}",                            // Exa
    r"gsk_[A-Za-z0-9]{10,}",                            // Groq
    r"syt_[A-Za-z0-9]{10,}",                            // Matrix
    r"retaindb_[A-Za-z0-9]{10,}",                       // RetainDB
    r"hsk-[A-Za-z0-9]{10,}",                            // Hindsight
    r"mem0_[A-Za-z0-9]{10,}",                           // Mem0
    r"brv_[A-Za-z0-9]{10,}",                            // ByteRover
    r"xai-[A-Za-z0-9]{30,}",                            // xAI
    r"ntn_[A-Za-z0-9]{10,}",                            // Notion
    r"fw-[A-Za-z0-9]{30,}",                             // Fireworks AI
    r"fw_[A-Za-z0-9]{30,}",                             // Fireworks AI
    r"fpk_[A-Za-z0-9]{30,}",                            // Fireworks AI: project
    r"glpat-[A-Za-z0-9_\-]{10,}",                       // GitLab: token of a person
    r"gloas-[A-Za-z0-9_\-]{10,}",                       // GitLab: OAuth
    r"gldt-[A-Za-z0-9_\-]{10,}",                        // GitLab: deployment
    r"glrt-[A-Za-z0-9_.\-]{10,}",                       // GitLab: runner
    r"glrtr-[A-Za-z0-9_.\-]{10,}",                      // GitLab: registration of a runner
    r"glcbt-[A-Za-z0-9_\-]{10,}",                       // GitLab: job
    r"glptt-[A-Za-z0-9_\-]{10,}",                       // GitLab: start of a pipeline
    r"glft-[A-Za-z0-9_\-]{10,}",                        // GitLab: feed
    r"glimt-[A-Za-z0-9_\-]{10,}",                       // GitLab: incoming mail
    r"glagent-[A-Za-z0-9_\-]{10,}",                     // GitLab: agent
    r"glsoat-[A-Za-z0-9_\-]{10,}",                      // GitLab: service account
    r"glffct-[A-Za-z0-9_\-]{10,}",                      // GitLab: feature flags
    r"glwt-[A-Za-z0-9_\-]{10,}",                        // GitLab: workspace
    r"GR1348941[A-Za-z0-9_\-]{10,}",                    // GitLab: old registration of a runner
    r"glsa_[A-Za-z0-9]{10,}(?:_[A-Fa-f0-9]{8})?",       // Grafana: service account
    r"glc_eyJ[A-Za-z0-9+/]{29,}={0,3}",                 // Grafana Cloud
    r"pk-lf-[A-Za-z0-9\-]{8,}",                         // Langfuse
];
