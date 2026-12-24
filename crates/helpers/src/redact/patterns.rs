//! The search patterns that find secrets. `test-kit/patterns.py` writes this file from the code of Hermes.

use crate::pattern::Pattern;

/// `agent.redact:_AGE_SECRET_KEY_RE`
pub(super) static AGE_SECRET_KEY: Pattern = Pattern::new(r"AGE-SECRET-KEY-1[0-9A-Z]{20,}", "");

/// `agent.redact_headers:_ALNUM_RUN_RE`
pub(super) static ALNUM_RUN: Pattern = Pattern::new(r"[A-Za-z0-9]{8,}", "");

/// `agent.redact_approval_display:_APPROVAL_BLANK_RE`
pub(super) static APPROVAL_BLANK: Pattern = Pattern::new(
    r"\n(?:[ \t\x{00a0}\x{1680}\x{2000}-\x{200a}\x{202f}\x{205f}\x{3000}]*\n){3,}",
    "",
);

/// `agent.redact_approval_display:_APPROVAL_NON_ASCII_RE`
pub(super) static APPROVAL_NON_ASCII: Pattern = Pattern::new(r"[^\x20-\x7e\t\n]+", "");

/// `agent.redact_approval_display:_APPROVAL_PAD_RE`
pub(super) static APPROVAL_PAD: Pattern = Pattern::new(
    r"(?<=\S)[ \t\x{00a0}\x{1680}\x{2000}-\x{200a}\x{202f}\x{205f}\x{3000}]{21,}|(?m:^)[ \t\x{00a0}\x{1680}\x{2000}-\x{200a}\x{202f}\x{205f}\x{3000}]{65,}",
    "",
);

/// `agent.redact_headers:_AUTH_GATE_RE`
pub(super) static AUTH_GATE: Pattern = Pattern::new(r"uthorization", "i");

/// `agent.redact_headers:_AUTH_HEADER_RE`
pub(super) static AUTH_HEADER: Pattern = Pattern::new(
    r#"((?:Proxy-)?Authorization:\s*)(?!\\s[*+?])(`?[A-Za-z][\w.+-]*\s+)?(?!(?:bearer|basic|bot|token|digest|negotiate|ntlm|oauth)(?=[`)\],.;:!?]*(?:[\s\"']|$)))([^\s\"']+)"#,
    "i",
);

/// `agent.redact_credential_stores:_AWS_CREDENTIAL_PROCESS_KEY_RE`
pub(super) static AWS_CREDENTIAL_PROCESS_KEY: Pattern = Pattern::new(
    r"^[ \t]*(?:[0-9]+(?:[|:\-]|\t)[ \t]*)?credential_process[ \t]*+=[ \t]*+",
    "m",
);

/// `agent.redact:_B64_PEM_RE`
pub(super) static B64_PEM: Pattern = Pattern::new(r"LS0tLS1CRUdJTi[A-Za-z0-9+/=]{60,}", "");

/// `agent.redact:_BASIC_PAIR_ASSIGN_RE`
pub(super) static BASIC_PAIR_ASSIGN: Pattern = Pattern::new(
    r#"(?<![A-Za-z0-9_.\-])([A-Za-z][A-Za-z0-9_.\-]{0,63})=([\"']?)([A-Za-z0-9._~\-]{2,})(?::(?!//)([^\s'\"/:@]+))\2(?![^\s;,&|)\]}\"'`])"#,
    "",
);

/// `agent.redact:_BASIC_PAIR_NAME_RE`
pub(super) static BASIC_PAIR_NAME: Pattern =
    Pattern::new(r"auth|basic|cred|login|proxy|userpass|userinfo", "i");

/// `agent.redact:_BEARER_RESIDUE_RE`
pub(super) static BEARER_RESIDUE: Pattern = Pattern::new(
    r"(?<![A-Za-z0-9_])Bearer\s+(?:\[[^\]]+\]|[A-Za-z0-9._~+/-]{20,}=*)",
    "i",
);

/// `agent.redact:_CFG_ANCHORED_RE`
pub(super) static CFG_ANCHORED: Pattern = Pattern::new(
    r#"(^[ \t]*(?:[0-9]+(?:[|:\-]|\t)[ \t]*)?(?:export[ \t]+)?[A-Za-z0-9_\-]*(?:api[ _.\-]?key|token|secret|passwd|password|credential|auth)[A-Za-z0-9_\-]*)=(['\"]?)([^\s&]+?)\2(?=[\s&]|$)"#,
    "im",
);

/// `agent.redact:_CFG_DOTTED_RE`
pub(super) static CFG_DOTTED: Pattern = Pattern::new(
    r#"(?<![A-Za-z0-9_.\-])([A-Za-z0-9_\-]++\.[A-Za-z0-9_.\-]*(?:api[ _.\-]?key|token|secret|passwd|password|credential|auth)[A-Za-z0-9_.\-]*+|[A-Za-z0-9_.\-]*(?:api[ _.\-]?key|token|secret|passwd|password|credential|auth)[A-Za-z0-9_.\-]*\.[A-Za-z0-9_.\-]++)=(['\"]?)([^\s&]+?)\2(?=[\s&]|$)"#,
    "i",
);

/// `agent.redact:_CFG_SECRET_WORD_RE`
pub(super) static CFG_SECRET_WORD: Pattern = Pattern::new(
    r"(?:api[ _.\-]?key|token|secret|passwd|password|credential|auth)",
    "i",
);

/// `agent.redact:_CLI_LOGIN_GATE`
pub(super) static CLI_LOGIN_GATE: Pattern =
    Pattern::new(r"(?:docker|podman|nerdctl)\s+login\b", "i");

/// `agent.redact:_CLI_LOGIN_P_RE`
pub(super) static CLI_LOGIN_P: Pattern = Pattern::new(
    r#"(?P<flag>\b(?:docker|podman|nerdctl)\s+login\b[^\n;|&]*?\s-p\s*)(?P<value>\"(?:\\[\s\S]|[^\"\\]){1,512}+\"|'(?:'\\''|[^']){1,512}+'|[\"'][^\n]*+|\S+)"#,
    "",
);

/// `agent.redact:_CLI_SECRET_ARGV_RE`
pub(super) static CLI_SECRET_ARGV: Pattern = Pattern::new(
    r#"(?P<flag>(?P<q>['\"])(?:--?(?:password|passwd|passphrase|pass|token|api[-_]?key|apikey|client[-_]?secret|access[-_]?key|account[-_]?key|auth[-_]?token|session[-_]?token|secret|bearer|credential)s?|(?:docker|podman|nerdctl)(?:\2)\s*,\s*(?:\2)login(?:\2)[^\n\])]*?(?:\2)-p)(?:\2))(?P<sep>\s*,\s*)(?P<value>\"(?!-)(?:\\.|[^\"\\\s]){1,512}+\"|'(?!-)(?:\\.|[^'\\\s]){1,512}+')(?!\s*:)"#,
    "i",
);

/// `agent.redact:_CLI_SECRET_FLAG_RE`
pub(super) static CLI_SECRET_FLAG: Pattern = Pattern::new(
    r#"(?P<flag>(?:(?<![\w-])--|(?<![\w\-)}\]])-)(?:password|passwd|passphrase|pass|token|api[-_]?key|apikey|client[-_]?secret|access[-_]?key|account[-_]?key|auth[-_]?token|session[-_]?token|secret|bearer|credential)s?)(?P<sep>\s*=|\s+)(?P<value>\"(?:\\[\s\S]|[^\"\\]){1,512}+\"|'(?:'\\''|[^']){1,512}+'|[\"'][^\n]*+|\S+)"#,
    "i",
);

/// `agent.redact:_CLI_SECRET_FLAG_GATE`
pub(super) static CLI_SECRET_FLAG_GATE: Pattern = Pattern::new(r"-{1,2}[A-Za-z]", "");

/// `agent.redact:_CONFIG_PLACEHOLDER_VALUE_RE`
pub(super) static CONFIG_PLACEHOLDER_VALUE: Pattern = Pattern::new(
    r"<[a-z]+(?:[ _-][a-z]+)+>|<(?:key|token|secret|password|value)>|true|false|yes|no|null|none|default",
    "i",
);

/// `agent.redact:_CONNSTR_GATE`
pub(super) static CONNSTR_GATE: Pattern =
    Pattern::new(r"(?:AccountKey|SharedAccessKey|SharedAccessSignature)", "i");

/// `agent.redact:_CONNSTR_SECRET_KEY_RE`
pub(super) static CONNSTR_SECRET_KEY: Pattern = Pattern::new(
    r#"(?P<flag>(?<![^;,?&'\"\s])(?:AccountKey|SharedAccessKey|(?P<sas>SharedAccessSignature))(?:=|[ \t]*+=[ \t]*+(?=[A-Za-z+/]*[0-9])(?=[A-Za-z0-9+/]{16,}={0,2}(?![\w.(]))))(?P<value>(?(2)(?:(?!sig=)[^;\s'\"&),`|]++&)*+(?:sig=)?[^;\s'\"&),`|]*+|[^;\s'\"&]+))"#,
    "i",
);

/// `agent.redact_control_split:_CONTROL_CHARS_RE`
pub(super) static CONTROL_CHARS: Pattern = Pattern::new(
    r"[\x00-\x1f\x7f\x{200b}-\x{200f}\x{2028}-\x{202f}\x{2060}\x{feff}]",
    "",
);

/// `agent.redact_headers:_COOKIE_ASSIGN_RE`
pub(super) static COOKIE_ASSIGN: Pattern = Pattern::new(
    r#"(?<![\w?&])((?:[A-Za-z0-9]+_)*+cookie\s*=(?!=)\s*)(?:(?P<q>[\"'])(?P<quoted>(?:(?!(?:\2))[^\\\r\n]|\\.)*)(?:\2)(?P<tail>(?:\\.|'[^'\r\n]*+'|\"[^\"\s\\,:{}\[\]]*+\"|[^\s\"'\\;&|<>(),]++)*+)|(?P<bare>(?:[^\s\"'`\\;,&|<>()]|&(?![&\s]|$)|;(?=[!#$%'*+\-.^_|~0-9A-Za-z]+=))+))"#,
    "i",
);

/// `agent.redact_headers:_COOKIE_HEADER_DOUBLE_QUOTED_RE`
pub(super) static COOKIE_HEADER_DOUBLE_QUOTED: Pattern = Pattern::new(
    r#"((?:^|[ \t])(?:-H(?:(?:[ \t]|\\\r?\n)*|=)|--header(?:(?:[ \t]|\\\r?\n)+|=))")((?:Set-)?Cookie:[ \t]*)([!#$%&\'*+\-.^_`|~0-9A-Za-z]+=(?:\\\r?\n|\\.|[^"\\\r\n])*)(")"#,
    "i",
);

/// `agent.redact_headers:_COOKIE_HEADER_INLINE_RE`
pub(super) static COOKIE_HEADER_INLINE: Pattern = Pattern::new(
    r#"(\b(?P<set>Set-)?Cookie:[ \t]*)(?:[!#$%&'*+\-.^_`|~0-9A-Za-z]+=(?:\"[^\"\r\n]*\"|(?:[^\s;\\\"'`]|'(?![\s'\"`;&|<>()]|$))*)(?:;[ \t]*[!#$%&'*+\-.^_`|~0-9A-Za-z]+=(?:\"[^\"\r\n]*\"|(?:[^\s;\\\"'`]|'(?![\s'\"`;&|<>()]|$))*))*|(?(2)[^\s\\\"';&|<>()$`*=]{16,}+(?![^\s;])|(?!)))"#,
    "i",
);

/// `agent.redact:_COOKIE_HEADER_JSON_RE`
pub(super) static COOKIE_HEADER_JSON: Pattern = Pattern::new(
    r#"("(?:Set-)?Cookie"\s*:\s*")((?:\\[^\r\n]|[^"\\\r\n])*)(")"#,
    "i",
);

/// `agent.redact:_COOKIE_HEADER_JSON_UNTERMINATED_RE`
pub(super) static COOKIE_HEADER_JSON_UNTERMINATED: Pattern = Pattern::new(
    r#"("(?:Set-)?Cookie"\s*:\s*")((?:\\[^\r\n]|[^"\\\r\n])*(?:\\)?)(?=\r?\n|\Z)"#,
    "im",
);

/// `agent.redact_headers:_COOKIE_HEADER_LINE_RE`
pub(super) static COOKIE_HEADER_LINE: Pattern = Pattern::new(
    r"(^[ \t]*(?:[<>][ \t]+)?(?:Set-)?Cookie:[ \t]*)([!#$%&'*+\-.^_`|~0-9A-Za-z]+=[^\r\n]*)",
    "im",
);

/// `agent.redact_headers:_COOKIE_HEADER_SINGLE_QUOTED_RE`
pub(super) static COOKIE_HEADER_SINGLE_QUOTED: Pattern = Pattern::new(
    r"((?:^|[ \t])(?:-H(?:(?:[ \t]|\\\r?\n)*|=)|--header(?:(?:[ \t]|\\\r?\n)+|=))')((?:Set-)?Cookie:[ \t]*)([!#$%&'*+\-.^_`|~0-9A-Za-z]+=[^'\r\n]*)(')",
    "i",
);

/// `agent.redact_headers:_COOKIE_HEADER_UNQUOTED_CURL_RE`
pub(super) static COOKIE_HEADER_UNQUOTED_CURL: Pattern = Pattern::new(
    r"((?:^|[ \t])(?:-H(?:(?:[ \t]|\\\r?\n)*|=)|--header(?:(?:[ \t]|\\\r?\n)+|=))(?:Set-)?Cookie:[ \t]*)([!#$%&'*+\-.^_`|~0-9A-Za-z]+=(?:\\[^\r\n]|[^ \t\r\n;&|<>()$`\\])*)",
    "im",
);

/// `agent.redact_control_split:_CSI_SEQ_RE`
pub(super) static CSI_SEQ: Pattern = Pattern::new(
    r"(?:\x1b\[|\x9b)[\x30-\x3f]*[\x20-\x2f]*[\x40-\x7e]|\x1b(?:[\x20-\x2f]+[\x30-\x7e]|[NO][^\x00-\x1f\x7f]|[78=>M])",
    "",
);

/// `agent.redact:_DB_CONNSTR_RE`
pub(super) static DB_CONNSTR: Pattern = Pattern::new(
    r"((?:postgres(?:ql)?|mysql|mongodb(?:\+srv)?|rediss?|amqps?)://[^:\s]*+:)((?:[^@\s:]++|:(?!//))++)(@)",
    "i",
);

/// `agent.redact_db_url:_DB_URL_QUERY_RE`
pub(super) static DB_URL_QUERY: Pattern = Pattern::new(
    r#"(?:postgres(?:ql)?|mysql|mariadb|mongodb|rediss?|amqps?)(?:\+[a-z0-9]++)?://(?:[^\s?#:]|:(?!//))*+\?[^\s#\"<>]+"#,
    "i",
);

/// `agent.redact_discord:_DISCORD_TOKEN_RE`
pub(super) static DISCORD_TOKEN: Pattern = Pattern::new(
    r"(?=(mfa\.[A-Za-z0-9_-]{84})(?![A-Za-z0-9_-]|\.[A-Za-z0-9_-]))|(?=([MNO][A-Za-z0-9_-]{22,27}\.[A-Za-z0-9_-]{6,7}\.[A-Za-z0-9_-]{27,})(?![A-Za-z0-9_-]|\.[A-Za-z0-9_-]))",
    "",
);

/// `agent.redact:_DISPLAY_CONTROL_RE`
pub(super) static DISPLAY_CONTROL: Pattern = Pattern::new(
    r"[\x00-\x1f\x7f\x80-\x9f\x{200b}-\x{200f}\x{202a}-\x{202e}\x{2060}-\x{2064}]",
    "",
);

/// `agent.redact:_DSN_PW_PLACEHOLDER_RE`
pub(super) static DSN_PW_PLACEHOLDER: Pattern = Pattern::new(
    r"<(?:[a-z][a-z_ -]*|[A-Z][A-Z_ -]*)>|\$\{?[A-Z_][A-Z0-9_]*\}?|%[A-Z_][A-Z0-9_]*%",
    "",
);

/// `agent.redact:_ENV_ASSIGN_RE`
pub(super) static ENV_ASSIGN: Pattern = Pattern::new(
    r#"([A-Z0-9_]{0,50}(?:API_?KEY|KEY|TOKEN|SECRET|PASSWORD|PASSWD|PASS|PW|CREDENTIAL|AUTH)[A-Z0-9_]{0,50})\s*=\s*(['\"]?)(\S+)\2"#,
    "",
);

/// `agent.redact:_ENV_ASSIGN_LOWER_RE`
pub(super) static ENV_ASSIGN_LOWER: Pattern = Pattern::new(
    r#"(?<![a-z0-9_])([a-z0-9_]+(?:_|^)(?:key|pass|pw|token|secret|password|passwd|credential|auth)(?=[^a-z0-9_]|$))\s*=\s*(['\"]?)(\S+)\2"#,
    "i",
);

/// `agent.redact:_ENV_DUMP_LINE_RE`
pub(super) static ENV_DUMP_LINE: Pattern =
    Pattern::new(r"^((?:export[ \t]+)?)([A-Z][A-Z0-9_]*)=(\S.*)$", "m");

/// `agent.redact:_ENV_LOOKUP_VALUE_RE`
pub(super) static ENV_LOOKUP_VALUE: Pattern =
    Pattern::new(r"^(?:os\.(?:getenv|environ)|process\.env|\$ENV\{)", "");

/// `agent.redact_discord:_ESCAPE_TAIL_RE`
pub(super) static ESCAPE_TAIL: Pattern = Pattern::new(
    r"(?:\\[nrtbf]|\\x[0-9A-Fa-f]{2}|%[0-9A-Fa-f]{2}|\\u[0-9A-Fa-f]{4}|(?:\x1b|\\x1b|\\033|\\e)\[[0-9;]*m)\Z",
    "",
);

/// `agent.redact:_EXC_UNSAFE_CHARS`
pub(super) static EXC_UNSAFE_CHARS: Pattern =
    Pattern::new(r"[\x00-\x09\x0b-\x1f\x7f\x85\x{2028}\x{2029}]", "");

/// `agent.redact:_FLAG_PLACEHOLDER_RE`
pub(super) static FLAG_PLACEHOLDER: Pattern = Pattern::new(
    r"(?:[A-Z][A-Z_]*|[a-z]{1,8}|[a-z]{1,8}_[a-z]{1,8}|[a-z]{1,8}[A-Z][a-z]{1,8})[\]).,:;]*|[-\[(<].*|[a-z][\w-]*=.*|\S*(?:xxx|XXX|\.\.\.)",
    "",
);

/// `agent.redact_connstr:_FORMAT_SLOT_RE`
pub(super) static FORMAT_SLOT: Pattern = Pattern::new(
    r"\{\s*+(?:[A-Za-z0-9_](?:[^;{}@$&#!]|![rsa](?=\s*+[:}]))*+)?\}",
    "",
);

/// `agent.redact:_FORM_BODY_RE`
pub(super) static FORM_BODY: Pattern = Pattern::new(
    r"^[A-Za-z_][A-Za-z0-9_.-]*=[^&\s]*(?:&[A-Za-z_][A-Za-z0-9_.-]*=[^&\s]*)+$",
    "",
);

/// `agent.redact:_GLUED_CREDENTIAL_ENV_RE`
pub(super) static GLUED_CREDENTIAL_ENV: Pattern =
    Pattern::new(r"PGPASSWORD|MYSQL_PWD|SSHPASS", "i");

/// `agent.redact_spaced_cfg:_IDENTIFIER_PATH_RE`
pub(super) static IDENTIFIER_PATH: Pattern =
    Pattern::new(r"[A-Za-z_$][\w$]*+(?:\.[A-Za-z_$][\w$]*+)*+", "");

/// `agent.redact_credential_stores:_INI_COLON_ASSIGN_RE`
pub(super) static INI_COLON_ASSIGN: Pattern = Pattern::new(
    r"(^[ \t]*(?:[0-9]+(?:[|:\-]|\t)[ \t]*)?([A-Za-z0-9_.\-]*+(?:(?<=api) (?=key)[A-Za-z0-9_.\-]*+)?+)(?:[ \t]++[=:][ \t]*+|[=:][ \t]++|[=:](?=\S+[ \t]+[^\s#])))(\S(?:[^\r\n]*\S)?)",
    "im",
);

/// `agent.redact_credential_stores:_INI_SECTION_RE`
pub(super) static INI_SECTION: Pattern = Pattern::new(
    r"^[ \t]*(?:[0-9]+(?:[|:\-]|\t)[ \t]*)?\[[^\[\]\s][^\[\]\r\n]*\][ \t]*+$",
    "m",
);

/// `agent.redact_credential_stores:_INI_SPACED_ASSIGN_RE`
pub(super) static INI_SPACED_ASSIGN: Pattern = Pattern::new(
    r"(^[ \t]*(?:[0-9]+(?:[|:\-]|\t)[ \t]*)?([A-Za-z0-9_.\-]*+(?:(?<=api) (?=key)[A-Za-z0-9_.\-]*+)?+)(?:[ \t]++=[ \t]*+|=[ \t]++|=(?=\S+[ \t]+[^\s#])))(\S(?:[^\r\n]*\S)?)",
    "im",
);

/// `agent.redact:_JSON_ANY_KEY_FIELD_RE`
pub(super) static JSON_ANY_KEY_FIELD: Pattern = Pattern::new(
    r#"("([A-Za-z0-9_.\-]{1,128}+)")\s*+:\s*+"((?:[^"\\\n]|\\.)++)""#,
    "",
);

/// `agent.redact:_JSON_ANY_KEY_FIELD_ESCAPED_RE`
pub(super) static JSON_ANY_KEY_FIELD_ESCAPED: Pattern = Pattern::new(
    r#"((\\++)"([A-Za-z0-9_.\-]{1,128}+)\2")\s*+:\s*+\2"([^"\\\n]++)\2""#,
    "",
);

/// `agent.redact:_JSON_FIELD_RE`
pub(super) static JSON_FIELD: Pattern = Pattern::new(
    r#"("(?:api_?[Kk]ey|token|secret|password|pgpassword|mysql_pwd|sshpass|access_token|refresh_token|auth_token|bearer|secret_value|raw_secret|secret_input|key_material|client[_.\-]?key[_.\-]?data|[\w.\-]*(?:secret|private|signing|encryption|encrypt|master|hmac|symmetric|access)[_.\-]?(?:key|Key|KEY))")\s*:\s*"([^"]+)""#,
    "i",
);

/// `agent.redact:_JSON_FIELD_ESCAPED_RE`
pub(super) static JSON_FIELD_ESCAPED: Pattern = Pattern::new(
    r#"((\\+)"(?:api_?[Kk]ey|token|secret|password|pgpassword|mysql_pwd|sshpass|access_token|refresh_token|auth_token|bearer|secret_value|raw_secret|secret_input|key_material|client[_.\-]?key[_.\-]?data|[\w.\-]*(?:secret|private|signing|encryption|encrypt|master|hmac|symmetric|access)[_.\-]?(?:key|Key|KEY))\2")\s*:\s*\2"([^"\\]+)\2""#,
    "i",
);

/// `agent.redact:_JSON_KEY_NAMES_FULL_RE`
pub(super) static JSON_KEY_NAMES_FULL: Pattern = Pattern::new(
    r"(?:api_?[Kk]ey|token|secret|password|pgpassword|mysql_pwd|sshpass|access_token|refresh_token|auth_token|bearer|secret_value|raw_secret|secret_input|key_material|client[_.\-]?key[_.\-]?data|[\w.\-]*(?:secret|private|signing|encryption|encrypt|master|hmac|symmetric|access)[_.\-]?(?:key|Key|KEY))",
    "i",
);

/// `agent.redact:_JSON_VALUE_SUFFIX_RE`
pub(super) static JSON_VALUE_SUFFIX: Pattern = Pattern::new(r"[_.\-]?(?:value|Value|VALUE)$", "");

/// `agent.redact:_JWT_RE`
pub(super) static JWT: Pattern =
    Pattern::new(r"eyJ[A-Za-z0-9_-]{10,}(?:\.[A-Za-z0-9_=-]{4,}){0,2}", "");

/// `agent.redact:_KEY_KEYWORD_RE`
pub(super) static KEY_KEYWORD: Pattern = Pattern::new(
    r"(?:api|auth|access|refresh|session|secret)[ _.\\-]?(?:key|token)|token|secret|passwd|password|pass|pw|credential|auth|key",
    "i",
);

/// `agent.redact_connstr:_KV_CONNSTR_COMPANION_RE`
pub(super) static KV_CONNSTR_COMPANION: Pattern = Pattern::new(
    r#"(?<![^\s;\"'])(?:host|server|data\s+source|address|addr|network\s+address|user\s*id|uid|user(?:name)?|database|dbname|hostaddr|initial\s+catalog|port)[ \t]*="#,
    "i",
);

/// `agent.redact:_KV_CONNSTR_GATE_RE`
pub(super) static KV_CONNSTR_GATE: Pattern = Pattern::new(r"(?:password|pwd)\s*=", "i");

/// `agent.redact_connstr:_KV_CONNSTR_PW_RE`
pub(super) static KV_CONNSTR_PW: Pattern =
    Pattern::new(r#"(?<![^\s;\"'])(?:password|pwd)[ \t]*=[ \t]*"#, "i");

/// `agent.redact_connstr:_KV_SEMICOLON_FIELD_RE`
pub(super) static KV_SEMICOLON_FIELD: Pattern = Pattern::new(
    r";[ \t]*(?:host|server|data\s+source|address|addr|network\s+address|user\s*id|uid|user(?:name)?|database|dbname|hostaddr|initial\s+catalog|port|password|pwd|driver|encrypt|pooling|integrated\s+security|trusted_connection|trustservercertificate|sslmode|ssl\s+mode|timeout|connect(?:ion)?\s+timeout|application\s+name|search\s+path)[ \t]*=",
    "i",
);

/// `agent.redaction.field_dumps:_LABELLED_FIELD_RE`
pub(super) static LABELLED_FIELD: Pattern = Pattern::new(
    r#"(^[ \t]{0,64}(?:[0-9]+(?:[|:\-]|\t)[ \t]*)?(?:db[ \t]{1,8})?field[ \t]{1,8}[A-Za-z0-9_.\-]{0,64}(?:api[ _.\-]?key|token|secret|passwd|password|credential|client[ _.\-]?key[ _.\-]?data|(?:private|signing|encryption|master|hmac)[ _.\-]?key)[A-Za-z0-9_.\-]{0,64})(:[ \t]{0,16}(?:[A-Za-z][A-Za-z0-9_\[\],.]{0,63}[ \t]{0,16}=[ \t]{0,16}|(?=['\"])))(\"(?:\\[^\r\n]|[^\"\\\r\n])*+\"|'(?:''|[^'\r\n])*+'|['\"][^\r\n]*+|<[^<>\r\n]{1,128}>|\$\{[^}\r\n]{1,128}\}|[^\s&]++)"#,
    "im",
);

/// `agent.redact:_LOG_LINE_STAMP`
pub(super) static LOG_LINE_STAMP: Pattern =
    Pattern::new(r"(?<=\d{4}-\d{2}-\d{2})[T ](?=\d{2}:\d{2}:\d{2})", "");

/// `agent.redact:_LOG_UNSAFE_CHARS`
pub(super) static LOG_UNSAFE_CHARS: Pattern =
    Pattern::new(r"[\x00-\x1f\x7f\x85\x{2028}\x{2029}]", "");

/// `agent.redact:_LONG_ALNUM_RUN_RE`
pub(super) static LONG_ALNUM_RUN: Pattern = Pattern::new(r"[A-Za-z0-9]{16,}+", "");

/// `agent.redact_headers:_MASKED_VALUE_RE`
pub(super) static MASKED_VALUE: Pattern = Pattern::new(
    r"(?:\*{3}|«redacted(?::[^»\s]*|-secret)»|\[REDACTED\])(?:\s|$)",
    "",
);

/// `agent.redact_credential_stores:_NETRC_LINE_RE`
pub(super) static NETRC_LINE: Pattern = Pattern::new(
    r"^([ \t]*(?:[0-9]+(?:[|:\-]|\t)[ \t]*)?)((?:machine|default|login|account|port|password)\b[^\r\n]*)",
    "m",
);

/// `agent.redact_credential_stores:_NETRC_TOKEN_RE`
pub(super) static NETRC_TOKEN: Pattern = Pattern::new(r#""(?:\\.|[^"\\\r\n])*"?|(?:\\.|\S)+"#, "");

/// `agent.redact:_NETWORK_PATH_USERINFO_RE`
pub(super) static NETWORK_PATH_USERINFO: Pattern = Pattern::new(
    r#"(?<![^\s\"'=(`,\[])(//)([^/\s?#@:\"]+):([^/\s?#@\"]{8,})@"#,
    "",
);

/// `agent.redact:_NUMERIC_FIELD_RE`
pub(super) static NUMERIC_FIELD: Pattern = Pattern::new(
    r#"(?<!\\)(\\*+)(["'])([A-Za-z0-9_.\-]{1,128}+)(\\*+)\2(\s*+:\s*+)-?\d[\d.eE+\-]*+(?![\w.])"#,
    "",
);

/// `agent.redact:_OPAQUE_PATH_SEGMENT_RE`
pub(super) static OPAQUE_PATH_SEGMENT: Pattern =
    Pattern::new(r"(?=[^.]*[a-z])(?=[^.]*[A-Z])(?=[^.]*[0-9])[^.]{16,}", "");

/// `agent.redact:_PASSWORD_KEY_RE`
pub(super) static PASSWORD_KEY: Pattern = Pattern::new(r"passwd|password|pass|pw", "i");

/// `agent.redact:_PASSWORD_WORD_RE`
pub(super) static PASSWORD_WORD: Pattern = Pattern::new(r"passwd|password", "i");

/// `agent.redact:_PATH_OR_VAR_VALUE_RE`
pub(super) static PATH_OR_VAR_VALUE: Pattern = Pattern::new(
    r"^(?:\$(?:\{[A-Za-z_]\w*[^}]*\}|[A-Za-z_]\w*)|\$\(|~|/)(?:[\w./:-]|\$(?:\{[A-Za-z_]\w*[^}]*\}|[A-Za-z_]\w*))*$",
    "",
);

/// `agent.redact_partial_keys:_PEM_BODY_LINE_RE`
pub(super) static PEM_BODY_LINE: Pattern = Pattern::new(
    r"[ \t]*(?![0-9A-Fa-f]+[ \t]*$)[A-Za-z0-9+/=]{16,}[ \t]*",
    "",
);

/// `agent.redact_partial_keys:_PEM_TRAILER_RE`
pub(super) static PEM_TRAILER: Pattern =
    Pattern::new(r"[ \t]*(?:[A-Za-z0-9+/]{1,15}={0,2}|==?)[ \t]*", "");

/// `agent.redact:_PGP_PRIVATE_KEY_RE`
pub(super) static PGP_PRIVATE_KEY: Pattern = Pattern::new(
    r"-----BEGIN PGP PRIVATE KEY BLOCK-----[\s\S]*?-----END PGP PRIVATE KEY BLOCK-----",
    "",
);

/// `agent.redact_secret_sources:_PLAIN_WORD_OR_HOST_RE`
pub(super) static PLAIN_WORD_OR_HOST: Pattern =
    Pattern::new(r"[A-Za-z][a-z]*|[a-z0-9-]+(?:\.[a-z0-9-]+)+", "");

/// `agent.redact:_PRIVATE_KEY_RE`
pub(super) static PRIVATE_KEY: Pattern = Pattern::new(
    r"-----BEGIN[A-Z ]*PRIVATE KEY-----[\s\S]*?-----END[A-Z ]*PRIVATE KEY-----",
    "",
);

/// `agent.redact_partial_keys:_PRIVATE_KEY_ARMOR_RE`
pub(super) static PRIVATE_KEY_ARMOR: Pattern =
    Pattern::new(r"-----(BEGIN|END)[A-Z ]*PRIVATE KEY-----", "");

/// `agent.redact:_PS_COLON_PARAM_RE`
pub(super) static PS_COLON_PARAM: Pattern = Pattern::new(r"-[A-Za-z]+:(.+)", "");

/// `agent.redact:_PUTTY_PRIVATE_LINES_RE`
pub(super) static PUTTY_PRIVATE_LINES: Pattern = Pattern::new(
    r"(?<![\w-])(Private-Lines:[ \t]*+[0-9]++[ \t]*+(?P<eol>(?:\r?\n|\\r\\n|\\n)))(?:[ \t]*+(?:[0-9]++(?:[|:]|\t)[ \t]*+)?[A-Za-z0-9+/=]{16,}+[ \t]*+(?:\r?\n|\\r\\n|\\n)?)++",
    "",
);

/// `agent.redact:_PYTEST_DIAGNOSTIC_LINE_RE`
pub(super) static PYTEST_DIAGNOSTIC_LINE: Pattern =
    Pattern::new(r"^(?P<prefix>[ \t]*E[ \t]{2,})(?P<body>.*)$", "");

/// `agent.redact:_PYTHON_EXCEPTION_LINE_RE`
pub(super) static PYTHON_EXCEPTION_LINE: Pattern = Pattern::new(
    r"^(?P<prefix>(?:[A-Za-z_]\w*\.)*[A-Za-z_]\w*(?:Error|Exception|Warning):[ \t]*)(?P<body>.*)$",
    "",
);

/// `agent.redact:_PYTHON_REPR_FIELD_RE`
pub(super) static PYTHON_REPR_FIELD: Pattern = Pattern::new(
    r#"'(?P<key>[A-Za-z_][A-Za-z0-9_]*)'(?P<sep>\s*:\s*)(?:(?P<single_prefix>[bB]?)'(?P<single_value>(?:\\.|[^'\\])+)'|(?P<double_prefix>[bB]?)\"(?P<double_value>(?:\\.|[^\"\\])+)\")"#,
    "",
);

/// `agent.redact_db_url:_QUERY_PW_HEAD_RE`
pub(super) static QUERY_PW_HEAD: Pattern = Pattern::new(r#"[^;&#\s\"'<>]*+"#, "");

/// `agent.redact_db_url:_QUERY_PW_KEY_RE`
pub(super) static QUERY_PW_KEY: Pattern =
    Pattern::new(r"[?&;](?:(?:ssl)?password|passwd|pwd)=", "i");

/// `agent.redact_db_url:_QUERY_PW_REST_RE`
pub(super) static QUERY_PW_REST: Pattern = Pattern::new(r#"[^&#\s\"'<>]*+"#, "");

/// `agent.redact:_REDACTION_MARKER_RE`
pub(super) static REDACTION_MARKER: Pattern = Pattern::new(
    r"\*{3}|«redacted(?::[^»\s]*|-secret)»|\[REDACTED(?: PRIVATE KEY\])?",
    "",
);

/// `agent.redact_headers:_REFERENCE_VALUE_RE`
pub(super) static REFERENCE_VALUE: Pattern = Pattern::new(
    r#"(?:(?P<name>\\?\$\{(?:env:)?[A-Za-z_$][\w$]*(?:\.[A-Za-z_$][\w$]*)*\}|\$[A-Z_][A-Z0-9_]*|\$env:[A-Za-z_]\w*|\{[A-Za-z_][\w.]*\}|%(?:\([A-Za-z_]\w*\))?s|%[A-Z_][A-Z0-9_]*%|(?:\$env|process\.env|import\.meta\.env)\.[A-Za-z_]\w*)|\$\((?:cat|printenv|op[ \t]+read|op[ \t]+item[ \t]+get|pass[ \t]+show|gopass[ \t]+show|gcloud[ \t]+secrets[ \t]+versions[ \t]+access|gcloud[ \t]+auth[ \t]+print\-access\-token|gcloud[ \t]+auth[ \t]+print\-identity\-token|gcloud[ \t]+auth[ \t]+application\-default[ \t]+print\-access\-token|gh[ \t]+auth[ \t]+token|vault[ \t]+kv[ \t]+get|vault[ \t]+read|vault[ \t]+print[ \t]+token|security[ \t]+find\-generic\-password|security[ \t]+find\-internet\-password|secret\-tool[ \t]+lookup)(?![\w.-])(?:[ \t]+(?:-(?:[^()<>|&;$`=\s]|\$(?:\{[A-Za-z_]\w*\}|[A-Za-z_]\w*+))*+(?:=(?:[^()<>|&;$`=\s]|\$(?:\{[A-Za-z_]\w*\}|[A-Za-z_]\w*+))*+)?|(?!-)(?:[^()<>|&;$`=\s]|\$(?:\{[A-Za-z_]\w*\}|[A-Za-z_]\w*+))++)){0,24}[ \t]*\)|\{\{(?:\s*\.?[A-Za-z_$][\w$]*(?:\.[A-Za-z_$][\w$]*)*(?:\[\s*(?:'[\w.-]+'|\"[\w.-]+\"|\d+)\s*\])*(?:\s*\|\s*[A-Za-z_$][\w$]*(?:\.[A-Za-z_$][\w$]*)*)*\s*\}\}|\.?(?:[A-Za-z_$][\w$]*(?:\.[A-Za-z_$][\w$]*)*)?)|<[A-Za-z][\w.-]*>)[`)\]},;]*"#,
    "",
);

/// `agent.redact_headers:_SECRET_HEADER_DOUBLE_QUOTED_RE`
pub(super) static SECRET_HEADER_DOUBLE_QUOTED: Pattern = Pattern::new(
    r#"((?:^|[ \t])(?:-H(?:(?:[ \t]|\\\r?\n)*|=)|--header(?:(?:[ \t]|\\\r?\n)+|=))")((?:x-api-key|x-goog-api-key|api-key|apikey|x-api-token|x-auth-token|x-access-token):[ \t]*)((?:\\\r?\n|\\.|[^"\\\r\n])+)(")"#,
    "i",
);

/// `agent.redact_headers:_SECRET_HEADER_INLINE_RE`
pub(super) static SECRET_HEADER_INLINE: Pattern = Pattern::new(
    r#"((?:x-api-key|x-goog-api-key|api-key|apikey|x-api-token|x-auth-token|x-access-token)[ \t]*:[ \t]*)((?:[<(&;|]+(?![\s;&|<>()]|$))?(?:[^\s\"';&|<>()`\\]|[;&|](?![\s;&|<>()]|$))+)"#,
    "i",
);

/// `agent.redact:_SECRET_HEADER_JSON_RE`
pub(super) static SECRET_HEADER_JSON: Pattern = Pattern::new(
    r#"("(?:x-api-key|x-goog-api-key|api-key|apikey|x-api-token|x-auth-token|x-access-token)"\s*:\s*")((?:\\[^\r\n]|[^"\\\r\n])+)(")"#,
    "i",
);

/// `agent.redact:_SECRET_HEADER_JSON_UNTERMINATED_RE`
pub(super) static SECRET_HEADER_JSON_UNTERMINATED: Pattern = Pattern::new(
    r#"("(?:x-api-key|x-goog-api-key|api-key|apikey|x-api-token|x-auth-token|x-access-token)"\s*:\s*")((?:\\[^\r\n]|[^"\\\r\n])*(?:\\)?)(?=\r?\n|\Z)"#,
    "im",
);

/// `agent.redact_headers:_SECRET_HEADER_LINE_RE`
pub(super) static SECRET_HEADER_LINE: Pattern = Pattern::new(
    r"(^[ \t]*(?:[<>][ \t]+)?(?:x-api-key|x-goog-api-key|api-key|apikey|x-api-token|x-auth-token|x-access-token)[ \t]*:[ \t]*)([^\r\n]+)",
    "im",
);

/// `agent.redact_headers:_SECRET_HEADER_SINGLE_QUOTED_RE`
pub(super) static SECRET_HEADER_SINGLE_QUOTED: Pattern = Pattern::new(
    r"((?:^|[ \t])(?:-H(?:(?:[ \t]|\\\r?\n)*|=)|--header(?:(?:[ \t]|\\\r?\n)+|=))')((?:x-api-key|x-goog-api-key|api-key|apikey|x-api-token|x-auth-token|x-access-token):[ \t]*)([^'\r\n]+)(')",
    "i",
);

/// `agent.redact_headers:_SECRET_HEADER_UNQUOTED_CURL_RE`
pub(super) static SECRET_HEADER_UNQUOTED_CURL: Pattern = Pattern::new(
    r"((?:^|[ \t])(?:-H(?:(?:[ \t]|\\\r?\n)*|=)|--header(?:(?:[ \t]|\\\r?\n)+|=))(?:x-api-key|x-goog-api-key|api-key|apikey|x-api-token|x-auth-token|x-access-token):)((?:\\[^\r\n]|[^ \t\r\n;&|<>()$`\\])+)",
    "im",
);

/// `agent.redact_secret_sources:_SECRET_LINE_RE`
pub(super) static SECRET_LINE: Pattern = Pattern::new(r"[A-Za-z0-9+/=]{16,}", "");

/// `agent.redact_db_url:_SIBLING_KEY_RE`
pub(super) static SIBLING_KEY: Pattern = Pattern::new(r";[A-Za-z_][A-Za-z0-9_.-]*=", "");

/// `agent.redact:_SIGNAL_PHONE_RE`
pub(super) static SIGNAL_PHONE: Pattern =
    Pattern::new(r"(?<![0-9A-Za-z_.])(\+[1-9]\d{6,14})(?![A-Za-z0-9])", "");

/// `agent.redact_spaced_cfg:_patterns`
pub(super) static SPACED_ANCHORED: Pattern = Pattern::new(
    r#"(?P<key>^[ \t]*(?:[0-9]+(?:[|:\-]|\t)[ \t]*)?(?:export[ \t]+)?(?P<name>(?:[A-Za-z0-9_.\-]|(?<=[Aa][Pp][Ii]) (?=[Kk][Ee][Yy]))++))(?:[ \t]++=(?![=>~])[ \t]*+|=(?![=>~])[ \t]++)(?:(?P<q>['\"])(?P<qv>(?:\\.|(?!(?:\3))[^\\\n])++)(?:\3)(?=[ \t]*+(?:[;,#]|//|\r?$))|(?P<uv>[^\s'\"]++)(?=(?:[ \t]++[#;][^\n]*+)?[ \t]*+\r?$))"#,
    "im",
);

/// `agent.redact_spaced_cfg:_patterns`
pub(super) static SPACED_DOTTED: Pattern = Pattern::new(
    r#"(?<![A-Za-z0-9_.\-])(?!(?<=[Aa][Pp][Ii] )[Kk][Ee][Yy])(?P<key>(?P<name>(?:[A-Za-z0-9_\-]|(?<=[Aa][Pp][Ii]) (?=[Kk][Ee][Yy]))*+\.(?:[A-Za-z0-9_.\-]|(?<=[Aa][Pp][Ii]) (?=[Kk][Ee][Yy]))*+))(?:[ \t]++=(?![=>~])[ \t]*+|=(?![=>~])[ \t]++)(?:(?P<q>['\"])(?P<qv>(?:\\.|(?!(?:\3))[^\\\n])++)(?:\3)(?=[ \t]*+(?:[;,#]|//|\r?$))|(?P<uv>[^\s'\"]++)(?=(?:[ \t]++[#;][^\n]*+)?[ \t]*+\r?$))"#,
    "m",
);

/// `agent.redact_spaced_cfg:_SPACED_EQ_RE`
pub(super) static SPACED_EQ: Pattern = Pattern::new(r"[ \t]=|=[ \t]", "");

/// `agent.redact_credential_stores:_CREDENTIAL_STORE_RES`
pub(super) static STORE_COLONS: Pattern = Pattern::new(
    r"(^[ \t]*(?:[0-9]+(?:[|:\-]|\t)[ \t]*)?(?:[^:\s=#]*:){2}(?:[^:\s]*:){2})(\S[^\r\n]*)",
    "m",
);

/// `agent.redact_credential_stores:_CREDENTIAL_STORE_RES`
pub(super) static STORE_NPM: Pattern = Pattern::new(
    r#"(:_(?:authToken|auth|password)[ \t]*=[ \t]*)(?!"?\$\{\w+\??\}"?[ \t\r]*$)(\S(?:[^\r\n]*\S)?)"#,
    "m",
);

/// `agent.redact:_STRICT_URL_PARAM_RE`
pub(super) static STRICT_URL_PARAM: Pattern = Pattern::new(
    r#"([?#&;])([A-Za-z0-9_.~+%\-]+)=([^#&;\s\"'<>]*(?:'[A-Za-z0-9_~+%\-][^#&;\s\"'<>]*)*)"#,
    "",
);

/// `agent.redact:_STRICT_URL_USERINFO_RE`
pub(super) static STRICT_URL_USERINFO: Pattern = Pattern::new(r#"//[^/\s?#@\"]+@"#, "");

/// `agent.redact:_STRONG_KEY_KEYWORD_RE`
pub(super) static STRONG_KEY_KEYWORD: Pattern = Pattern::new(
    r"(?:api|auth|access|refresh|session|id|bearer)[ _.\\-]?(?:key|token)|key[ _.\\-]?material|secret|passwd|password|pass|pw|credential|auth|bearer",
    "i",
);

/// `agent.redact:_TELEGRAM_RE`
pub(super) static TELEGRAM: Pattern = Pattern::new(
    r"(?P<boundary>\\[nrtbfv]|\\x[0-9a-fA-F]{2}|\\u[0-9a-fA-F]{4}|\\U[0-9a-fA-F]{8}|%[0-9a-fA-F]{2}|(?P<csi>(?:\x1b|\\x1b|\\u001[bB]|\\033)\[[0-?]*[ -/]*[@-~])|(?<![A-Za-z_\d]))(?P<bot>bot)?(?P<id>\d{8,}):(?P<body>[-A-Za-z0-9_]{30,})",
    "",
);

/// `agent.redact:_URL_BARE_TOKEN_RE`
pub(super) static URL_BARE_TOKEN: Pattern = Pattern::new(
    r#"((?:https?|wss?|git|ssh|ftp|ftps|sftp)://)([^\s:@/\"]{8,})(@[^\s]+)"#,
    "i",
);

/// `agent.redact:_URL_USERINFO_PAIR_RE`
pub(super) static URL_USERINFO_PAIR: Pattern = Pattern::new(r#"(//)([^/\s?#@\"]+)@"#, "");

/// `agent.redact:_VERSION_TAG_RE`
pub(super) static VERSION_TAG: Pattern = Pattern::new(r"^[vV]?\d+(\.\d+)+", "");

/// `agent.redact:_WEBAPP_LINK_CREDENTIAL_RE`
pub(super) static WEBAPP_LINK_CREDENTIAL: Pattern = Pattern::new(
    r"((?<![A-Za-z0-9_-])hermes-session=|/webapp/launch#(?:[^\s#]*?&)?ticket=)[A-Za-z0-9_-]{20,}",
    "",
);

/// `agent.redact:_WEBHOOK_URL_RE`
pub(super) static WEBHOOK_URL: Pattern = Pattern::new(
    r#"(https?://hooks\.slack(?:-gov)?\.com\.?(?::\d+)?/workflows/[A-Z0-9]+/[A-Z0-9]+/\d+/)([A-Za-z0-9]{8,})|(https?://hooks\.slack(?:-gov)?\.com\.?(?::\d+)?/(?:services|workflows|triggers)/[A-Z0-9]+/[A-Z0-9]+/)(?!\d+/)([A-Za-z0-9]{8,})|(https?://(?:canary\.|ptb\.|www\.)?discord(?:app)?\.com\.?(?::\d+)?/api/(?:v\d+/)?webhooks/\d+/)([\w-]{8,})|(https?://[A-Za-z0-9.-]*\.?(?:webhook\.office\.com\.?(?::\d+)?/webhookb2|outlook\.office\.com\.?(?::\d+)?/webhook)/)([\w@/%+=-]{8,})|(https?://[A-Za-z0-9.-]+\.(?:logic\.azure\.com|api\.powerplatform\.com)\.?(?::\d+)?/(?:[^\s?#\"'<>/]{1,128}/){0,8}workflows/[^\s?#\"'<>]{1,512}?\?(?:[^\s#\"'<>]{0,1024}?&)?sig=)([A-Za-z0-9_%-]{8,})"#,
    "i",
);

/// `agent.redact:_WORD_TAG_RE`
pub(super) static WORD_TAG: Pattern = Pattern::new(r"[a-z]++(?:[.\-][a-z]++)*+", "");

/// `agent.redact:_YAML_ASSIGN_RE`
pub(super) static YAML_ASSIGN: Pattern = Pattern::new(
    r#"(^[ \t]*+(?:[0-9]+(?:[|:\-]|\t)[ \t]*)?[A-Za-z0-9_.\-]*(?:api[ _.\-]?key|token|secret|passwd|password|credential|client[ _.\-]?key[ _.\-]?data|(?:private|signing|encryption|master|hmac)[ _.\-]?key)[A-Za-z0-9_.\-]*+)(:[ \t]*+)(\"(?:\\[^\r\n]|[^\"\\\r\n])*\"|'(?:''|[^'\r\n])*'|['\"][^\r\n]*|[^\s&]++)"#,
    "im",
);

/// `agent.redact:_YAML_CFG_WORD_RE`
pub(super) static YAML_CFG_WORD: Pattern = Pattern::new(
    r"(?:api[ _.\-]?key|token|secret|passwd|password|credential|client[ _.\-]?key[ _.\-]?data|(?:private|signing|encryption|master|hmac)[ _.\-]?key)",
    "i",
);

/// `agent.redact:_ZHIPU_API_KEY_RE`
pub(super) static ZHIPU_API_KEY: Pattern = Pattern::new(
    r"(?<![A-Za-z0-9_.-])([0-9a-f]{32}\.[A-Za-z0-9]{16,})(?![A-Za-z0-9_.-])",
    "",
);

/// How the known kinds of keys begin and go on. It is `agent.redact:_PREFIX_PATTERNS`.
pub(super) const KEYS: [&str; 63] = [
    r"sk-[A-Za-z0-9_-](?:\.?[A-Za-z0-9_-]){9,}",
    r"ctx7sk-[A-Za-z0-9_-]{10,}",
    r"ghp_[A-Za-z0-9]{10,}",
    r"github_pat_[A-Za-z0-9_]{10,}",
    r"gho_[A-Za-z0-9]{10,}",
    r"ghu_[A-Za-z0-9]{10,}",
    r"ghs_[A-Za-z0-9]{10,}",
    r"ghr_[A-Za-z0-9]{10,}",
    r"xapp-\d+-[A-Za-z0-9-]{10,}",
    r"xox[baprs]-[A-Za-z0-9-]{10,}",
    r"AIza[A-Za-z0-9_-]{30,}",
    r"GOCSPX-[A-Za-z0-9_-]{8,}",
    r"ya29\.(?:[a-z]\.)?[A-Za-z0-9_-]{20,}",
    r"AQ\.[A-Za-z0-9_-]{40,}",
    r"1//0[A-Za-z0-9_-]{20,}",
    r"pplx-[A-Za-z0-9]{10,}",
    r"fal_[A-Za-z0-9_-]{10,}",
    r"fc-[A-Za-z0-9]{10,}",
    r"bb_live_[A-Za-z0-9_-]{10,}",
    r"gAAAA[A-Za-z0-9_=-]{20,}",
    r"AKIA[A-Z0-9]{16}",
    r"sk_live_[A-Za-z0-9]{10,}",
    r"sk_test_[A-Za-z0-9]{10,}",
    r"rk_live_[A-Za-z0-9]{10,}",
    r"SG\.(?:[A-Za-z0-9_-]{22,}\.[A-Za-z0-9_-]{10,}|(?![a-z0-9_]{22,}(?![A-Za-z0-9_-]))(?![A-Z0-9_]{22,}(?![A-Za-z0-9_-]))[A-Za-z0-9_-]{22,}(?!\())",
    r"hf_[A-Za-z0-9]{10,}",
    r"r8_[A-Za-z0-9]{10,}",
    r"npm_[A-Za-z0-9]{10,}",
    r"pypi-[A-Za-z0-9_-]{10,}",
    r"dop_v1_[A-Za-z0-9]{10,}",
    r"doo_v1_[A-Za-z0-9]{10,}",
    r"am_(?:org_)?[A-Za-z0-9]{20,}",
    r"sk_[A-Za-z0-9_]{10,}",
    r"tvly-(?:[A-Za-z0-9]{1,8}-){0,3}[A-Za-z0-9]{10,}",
    r"exa_[A-Za-z0-9]{10,}",
    r"gsk_[A-Za-z0-9]{10,}",
    r"syt_[A-Za-z0-9]{10,}",
    r"retaindb_[A-Za-z0-9]{10,}",
    r"hsk-[A-Za-z0-9]{10,}",
    r"mem0_[A-Za-z0-9]{10,}",
    r"brv_[A-Za-z0-9]{10,}",
    r"xai-[A-Za-z0-9]{30,}",
    r"ntn_[A-Za-z0-9]{10,}",
    r"fw-[A-Za-z0-9]{30,}",
    r"fw_[A-Za-z0-9]{30,}",
    r"fpk_[A-Za-z0-9]{30,}",
    r"glpat-[A-Za-z0-9_\-]{10,}",
    r"gloas-[A-Za-z0-9_\-]{10,}",
    r"gldt-[A-Za-z0-9_\-]{10,}",
    r"glrt-[A-Za-z0-9_.\-]{10,}",
    r"glrtr-[A-Za-z0-9_.\-]{10,}",
    r"glcbt-[A-Za-z0-9_\-]{10,}",
    r"glptt-[A-Za-z0-9_\-]{10,}",
    r"glft-[A-Za-z0-9_\-]{10,}",
    r"glimt-[A-Za-z0-9_\-]{10,}",
    r"glagent-[A-Za-z0-9_\-]{10,}",
    r"glsoat-[A-Za-z0-9_\-]{10,}",
    r"glffct-[A-Za-z0-9_\-]{10,}",
    r"glwt-[A-Za-z0-9_\-]{10,}",
    r"GR1348941[A-Za-z0-9_\-]{10,}",
    r"glsa_[A-Za-z0-9]{10,}(?:_[A-Fa-f0-9]{8})?",
    r"glc_eyJ[A-Za-z0-9+/]{29,}={0,3}",
    r"pk-lf-[A-Za-z0-9\-]{8,}",
];
