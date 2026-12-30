//! Help from Hermes Agent v1.0.8 `hermes_cli/subcommands/webhook.py`.
//! See `test-kit/HERMES-LICENSE` for the MIT notice.

pub(super) const USAGE: &str = "Usage: ferrmes webhook {subscribe|list|remove|test|pending|flush}
Run 'ferrmes webhook --help' for details.
";

pub(super) const HELP: &str = "usage: ferrmes webhook [-h]
                      {subscribe,add,list,ls,remove,rm,test,pending,flush} ...

Create, list, and remove webhook subscriptions for event-driven agent
activation

positional arguments:
  {subscribe,add,list,ls,remove,rm,test,pending,flush}
    subscribe (add)     Create a webhook subscription
    list (ls)           List all dynamic subscriptions
    remove (rm)         Remove a subscription
    test                Send a test POST to a webhook route
    pending             Show events queued for a batched cron route
    flush               Run a batched cron route's queued events now

options:
  -h, --help            show this help message and exit
";

pub(super) const HELP_SUBSCRIBE: &str =
    "usage: ferrmes webhook subscribe [-h] [--prompt PROMPT] [--events EVENTS]
                                [--description DESCRIPTION] [--skills SKILLS]
                                [--deliver DELIVER]
                                [--deliver-chat-id DELIVER_CHAT_ID]
                                [--secret SECRET]
                                [--signature {generic,github,gitlab,linear}]
                                [--route-profile PROFILE] [--deliver-only]
                                [--mirror-to-session] [--script SCRIPT]
                                [--cron-job CRON_JOB] [--batch-window SECONDS]
                                [--batch-max EVENTS]
                                name

positional arguments:
  name                  Route name (used in URL: /webhooks/<name>)

options:
  -h, --help            show this help message and exit
  --prompt PROMPT       Prompt template with {dot.notation} payload refs
  --events EVENTS       Comma-separated event types to accept
  --description DESCRIPTION
                        What this subscription does
  --skills SKILLS       Comma-separated skill names to load
  --deliver DELIVER     Delivery target name: log, telegram, discord, slack,
                        etc. Pass the chat ID with --deliver-chat-id.
  --deliver-chat-id DELIVER_CHAT_ID
                        Target chat ID for cross-platform delivery
  --secret SECRET       HMAC secret (auto-generated if omitted)
  --signature {generic,github,gitlab,linear}
                        Signature scheme this route accepts; every other
                        header family is rejected. generic (default for new
                        routes) = X-Webhook-Signature-V2 + X-Webhook-Timestamp
                        or Standard Webhooks/Svix; github = X-Hub-
                        Signature-256; gitlab = X-Gitlab-Token or a GitLab
                        signing token; linear = Linear-Signature. Kept on
                        update when omitted.
  --route-profile PROFILE
                        Bind the route to a multiplexed profile: only POSTs to
                        /p/PROFILE/webhooks/<name> are accepted and the agent
                        runs as that profile (default: default; kept on
                        update). Changing an existing route's profile rotates
                        its HMAC secret unless a different --secret is
                        supplied. Distinct from the global -p/--profile, which
                        picks the gateway whose subscriptions file is written.
  --deliver-only        Skip the agent — deliver the rendered prompt directly
                        as the message. Zero LLM cost. Requires --deliver to
                        be a real target (not 'log').
  --mirror-to-session   Also write each delivered message into the target
                        chat's session, so replying to it in that chat has
                        context. Only for sources whose content you trust in
                        your conversation.
  --script SCRIPT       Filter/transform script under ~/.hermes/scripts/. The
                        route payload is passed as JSON on stdin; empty
                        stdout, [SILENT], or a nonzero exit code ignores the
                        webhook.
  --cron-job CRON_JOB   Fire an existing cron job (by ID or name) when this
                        route receives an event, instead of starting a fresh
                        agent run. The rendered --prompt template is passed to
                        the job as transient per-run context; the job's own
                        prompt, skills, and delivery settings apply. Mutually
                        exclusive with --deliver-only.
  --batch-window SECONDS
                        With --cron-job: queue distinct events and fire the
                        job ONCE for all of them after SECONDS without a new
                        event (default off: every event fires the job).
  --batch-max EVENTS    With --cron-job: start the queued run as soon as
                        EVENTS events are waiting (default 20).
";

pub(super) const HELP_LIST: &str = "usage: ferrmes webhook list [-h]

options:
  -h, --help  show this help message and exit
";

pub(super) const HELP_REMOVE: &str = "usage: ferrmes webhook remove [-h] name

positional arguments:
  name        Subscription name to remove

options:
  -h, --help  show this help message and exit
";

pub(super) const HELP_TEST: &str = "usage: ferrmes webhook test [-h] [--payload PAYLOAD] name

positional arguments:
  name               Subscription name to test

options:
  -h, --help         show this help message and exit
  --payload PAYLOAD  JSON payload to send (default: test payload)
";

pub(super) const HELP_PENDING: &str = "usage: ferrmes webhook pending [-h] name

positional arguments:
  name        Subscription name

options:
  -h, --help  show this help message and exit
";

pub(super) const HELP_FLUSH: &str = "usage: ferrmes webhook flush [-h] name

positional arguments:
  name        Subscription name

options:
  -h, --help  show this help message and exit
";

// difflib.get_close_matches sums recursively matched contiguous blocks.
// Both sequences are short: anything over 21 characters misses a 0.6 cutoff
// even if it contains every letter of "subscribe".
fn matched(candidate: &[char], word: &[char]) -> usize {
    let mut best = (0, 0, 0);
    for (i, first) in candidate.iter().enumerate() {
        for (j, other) in word.iter().enumerate() {
            if first == other {
                let length = candidate[i..]
                    .iter()
                    .zip(&word[j..])
                    .take_while(|(a, b)| a == b)
                    .count();
                if length > best.0 {
                    best = (length, i, j);
                }
            }
        }
    }
    let (length, i, j) = best;
    if length == 0 {
        return 0;
    }
    length
        + matched(&candidate[..i], &word[..j])
        + matched(&candidate[i + length..], &word[j + length..])
}

pub(super) fn unknown(action: &str) -> String {
    let word: Vec<_> = action.chars().take(22).collect();
    let mut near = vec![];
    for name in [
        "subscribe",
        "add",
        "list",
        "ls",
        "remove",
        "rm",
        "test",
        "pending",
        "flush",
    ] {
        let total = name.len() + word.len();
        let common = matched(&name.chars().collect::<Vec<_>>(), &word);
        if 10 * common >= 3 * total {
            near.push((common, total, name));
        }
    }
    near.sort_unstable_by(|(a, x, left), (b, y, right)| {
        (b * x).cmp(&(a * y)).then_with(|| right.cmp(left))
    });
    let choices = near
        .iter()
        .take(3)
        .map(|(_, _, name)| *name)
        .collect::<Vec<_>>()
        .join(", ");
    let hint = if choices.is_empty() {
        String::new()
    } else {
        format!("Did you mean: {choices}?\n")
    };
    format!(
        "ferrmes webhook: '{action}' is not a \x60ferrmes webhook\x60 command.\n{hint}Run \x60ferrmes webhook --help\x60 to see all commands."
    )
}
