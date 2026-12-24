//! `sqlite3`, with the crate `rusqlite`.
//!
//! A cursor reads all rows at once, where Python reads the next row when somebody asks for it.

use std::{collections::VecDeque, path::PathBuf, time::Duration};

use fallible_iterator::FallibleIterator;
use ferrmes_objects::Caller;
use futures_util::future::BoxFuture;
use rusqlite::{
    Batch, Connection, Error as Failure, InterruptHandle, OpenFlags, Statement,
    backup::{Backup, StepResult},
    config::DbConfig,
    ffi,
    functions::FunctionFlags,
    types::{Value, ValueRef},
};

use crate::{arguments::class_name, forms::apart, iterate::over, operator, prelude::*};

const ERROR: &str = "sqlite3:Error";
const DATABASE: &str = "sqlite3:DatabaseError";
const OPERATIONAL: &str = "sqlite3:OperationalError";
const PROGRAMMING: &str = "sqlite3:ProgrammingError";
const INTERFACE: &str = "sqlite3:InterfaceError";
const ROW: &str = "sqlite3:Row";
const CONNECTION: &str = "sqlite3:Connection";

fn wrong_use(text: impl Into<Val>) -> Error {
    Error::new(PROGRAMMING, text)
}

macro_rules! codes {
    ($($name:ident),* $(,)?) => {
        /// `sqlite_errorname`.
        fn name_of(code: i32) -> &'static str {
            match code {
                $(ffi::$name => stringify!($name),)*
                _ => "unknown",
            }
        }

        static CODES: Names = &[$(
            (concat!("sqlite3:", stringify!($name)), value!(ffi::$name)),
        )*];
    };
}

codes! {
    SQLITE_ABORT,
    SQLITE_AUTH,
    SQLITE_BUSY,
    SQLITE_BUSY_RECOVERY,
    SQLITE_BUSY_SNAPSHOT,
    SQLITE_BUSY_TIMEOUT,
    SQLITE_CANTOPEN,
    SQLITE_CANTOPEN_FULLPATH,
    SQLITE_CANTOPEN_ISDIR,
    SQLITE_CONSTRAINT,
    SQLITE_CONSTRAINT_CHECK,
    SQLITE_CONSTRAINT_FOREIGNKEY,
    SQLITE_CONSTRAINT_NOTNULL,
    SQLITE_CONSTRAINT_PRIMARYKEY,
    SQLITE_CONSTRAINT_ROWID,
    SQLITE_CONSTRAINT_TRIGGER,
    SQLITE_CONSTRAINT_UNIQUE,
    SQLITE_CORRUPT,
    SQLITE_CORRUPT_INDEX,
    SQLITE_CORRUPT_SEQUENCE,
    SQLITE_CORRUPT_VTAB,
    SQLITE_DONE,
    SQLITE_ERROR,
    SQLITE_ERROR_SNAPSHOT,
    SQLITE_FULL,
    SQLITE_INTERNAL,
    SQLITE_INTERRUPT,
    SQLITE_IOERR,
    SQLITE_IOERR_FSYNC,
    SQLITE_IOERR_READ,
    SQLITE_IOERR_SHORT_READ,
    SQLITE_IOERR_WRITE,
    SQLITE_LOCKED,
    SQLITE_LOCKED_SHAREDCACHE,
    SQLITE_MISMATCH,
    SQLITE_MISUSE,
    SQLITE_NOLFS,
    SQLITE_NOMEM,
    SQLITE_NOTADB,
    SQLITE_NOTFOUND,
    SQLITE_OK,
    SQLITE_PERM,
    SQLITE_PROTOCOL,
    SQLITE_RANGE,
    SQLITE_READONLY,
    SQLITE_READONLY_DBMOVED,
    SQLITE_READONLY_DIRECTORY,
    SQLITE_READONLY_RECOVERY,
    SQLITE_ROW,
    SQLITE_SCHEMA,
    SQLITE_TOOBIG,
}

macro_rules! settings {
    ($($name:ident),* $(,)?) => {
        /// A setting of `Connection.setconfig`.
        fn setting_of(number: i128) -> Result<DbConfig> {
            [$(DbConfig::$name),*]
                .into_iter()
                .find(|setting| i128::from(*setting as i32) == number)
                .ok_or_else(|| value_error(format!("unknown config 'op': {number}")))
        }

        static SETTINGS: Names = &[$(
            (concat!("sqlite3:", stringify!($name)), value!(DbConfig::$name as i32)),
        )*];
    };
}

settings! {
    SQLITE_DBCONFIG_ENABLE_FKEY,
    SQLITE_DBCONFIG_ENABLE_TRIGGER,
    SQLITE_DBCONFIG_ENABLE_FTS3_TOKENIZER,
    SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE,
    SQLITE_DBCONFIG_ENABLE_QPSG,
    SQLITE_DBCONFIG_TRIGGER_EQP,
    SQLITE_DBCONFIG_RESET_DATABASE,
    SQLITE_DBCONFIG_DEFENSIVE,
    SQLITE_DBCONFIG_WRITABLE_SCHEMA,
    SQLITE_DBCONFIG_LEGACY_ALTER_TABLE,
    SQLITE_DBCONFIG_DQS_DML,
    SQLITE_DBCONFIG_DQS_DDL,
    SQLITE_DBCONFIG_ENABLE_VIEW,
    SQLITE_DBCONFIG_LEGACY_FILE_FORMAT,
    SQLITE_DBCONFIG_TRUSTED_SCHEMA,
}

/// The class that Python takes for a code of the library.
fn class_of(code: i32) -> &'static str {
    match code & 0xff {
        ffi::SQLITE_INTERNAL | ffi::SQLITE_NOTFOUND => "sqlite3:InternalError",
        ffi::SQLITE_NOMEM => "builtins:MemoryError",
        ffi::SQLITE_ERROR
        | ffi::SQLITE_PERM
        | ffi::SQLITE_ABORT
        | ffi::SQLITE_BUSY
        | ffi::SQLITE_LOCKED
        | ffi::SQLITE_READONLY
        | ffi::SQLITE_INTERRUPT
        | ffi::SQLITE_IOERR
        | ffi::SQLITE_FULL
        | ffi::SQLITE_CANTOPEN
        | ffi::SQLITE_PROTOCOL
        | ffi::SQLITE_EMPTY
        | ffi::SQLITE_SCHEMA => OPERATIONAL,
        ffi::SQLITE_TOOBIG => "sqlite3:DataError",
        ffi::SQLITE_CONSTRAINT | ffi::SQLITE_MISMATCH => "sqlite3:IntegrityError",
        ffi::SQLITE_MISUSE | ffi::SQLITE_RANGE => INTERFACE,
        _ => DATABASE,
    }
}

fn error_of(failure: Failure) -> Error {
    let (code, text) = match failure {
        Failure::SqliteFailure(error, text) => {
            let known = || ffi::code_to_str(error.extended_code).to_owned();
            (error.extended_code, text.unwrap_or_else(known))
        }
        Failure::SqlInputError { error, msg, .. } => (error.extended_code, msg),
        Failure::NulError(_) => return wrong_use("the query contains a null character"),
        other => return Error::new(DATABASE, other.to_string()),
    };
    // The crate writes the path behind this text.
    let text = if code & 0xff == ffi::SQLITE_CANTOPEN {
        text.split(": ").next().unwrap_or_default().to_owned()
    } else {
        text
    };
    Error::new(class_of(code), text)
        .with("sqlite_errorcode", code)
        .with("sqlite_errorname", name_of(code))
}

/// `sqlite3.Connection`.
struct Database {
    connection: Mutex<Option<Connection>>,
    /// The word after `BEGIN`. `None` starts no transaction by itself.
    isolation: Mutex<Option<String>>,
    row_factory: Mutex<Val>,
    /// It makes the values of columns with text: `str`, `bytes` or a function that gets the bytes.
    text_factory: Mutex<Val>,
    interrupt: InterruptHandle,
}

impl Object for Database {
    fn class(&self) -> &'static str {
        "sqlite3:Connection"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let ask = |work: fn(&Connection) -> Val| lock(&self.connection).as_ref().map(work);
        match name {
            "row_factory" => Some(lock(&self.row_factory).clone()),
            "text_factory" => Some(lock(&self.text_factory).clone()),
            "isolation_level" => Some(lock(&self.isolation).clone().into()),
            "in_transaction" => ask(|connection| (!connection.is_autocommit()).into()),
            "total_changes" => ask(|connection| i128::from(connection.total_changes()).into()),
            _ => None,
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        match name {
            "row_factory" => *lock(&self.row_factory) = value,
            "text_factory" => *lock(&self.text_factory) = value,
            "isolation_level" => *lock(&self.isolation) = value.text().map(str::to_owned),
            _ => return false,
        }
        true
    }
}

impl Database {
    fn with<T>(&self, work: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let connection = lock(&self.connection);
        let connection = connection.as_ref();
        work(connection.ok_or_else(closed)?)
    }

    /// `COMMIT` or `ROLLBACK`, when there is a transaction.
    fn end(&self, how: &str) -> Result<()> {
        self.with(|connection| {
            if connection.is_autocommit() {
                return Ok(());
            }
            connection.execute_batch(how).map_err(error_of)
        })
    }
}

async fn connect(mut args: Args, world: &World) -> Result {
    let factory = args.given(5, "factory").cloned();
    if let Some(class) = factory
        && world.name_of(&class).as_deref() != Some(CONNECTION)
    {
        args.named.retain(|(name, _)| name != "factory");
        return world.call(&class, "__call__", args).await;
    }
    let text = world.name("builtins:str")?;
    apart(move || open(&args, text)).await
}

/// `sqlite3.Connection.__init__`, for a class of Hermes that comes from it.
async fn init(mut args: Args, world: &World) -> Result<()> {
    let object = args.items.remove(0);
    let text = world.name("builtins:str")?;
    let content = apart(move || open(&args, text)).await?;
    world.fill(&object, content);
    Ok(())
}

fn open(args: &Args, text_factory: Val) -> Result {
    let name = args.path(0, "database")?;
    let is_address = args.flag(7, "uri", false);
    let limit = args.float(1, "timeout")?.unwrap_or(5.0);
    let isolation = match args.given(3, "isolation_level") {
        None => Some(String::new()),
        Some(level) => level.text().map(str::to_owned),
    };
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_CREATE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    flags.set(OpenFlags::SQLITE_OPEN_URI, is_address);
    // This build of the library reads each `file:` name as an address. Python does it only when somebody asks.
    let name = if !is_address && name.as_os_str().as_encoded_bytes().starts_with(b"file:") {
        PathBuf::from("./").join(name)
    } else {
        name
    };
    let connection = Connection::open_with_flags(name, flags).map_err(error_of)?;
    let limit = Duration::try_from_secs_f64(limit.max(0.0)).unwrap_or(Duration::MAX);
    connection
        .busy_timeout(limit.min(Duration::from_millis(i32::MAX.unsigned_abs().into())))
        .map_err(error_of)?;
    // The same: this build switches foreign keys on.
    connection
        .set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_FKEY, false)
        .map_err(error_of)?;
    Ok(Val::object(Database {
        interrupt: connection.get_interrupt_handle(),
        text_factory: Mutex::new(text_factory),
        connection: Mutex::new(Some(connection)),
        isolation: Mutex::new(isolation),
        row_factory: Mutex::default(),
    }))
}

/// The value of a parameter for the library.
fn to_sql(value: &Val, place: usize) -> Result<Value> {
    Ok(match value {
        Val::None => Value::Null,
        Val::Float(number) => Value::Real(*number),
        Val::Bytes(bytes) => Value::Blob(bytes.to_vec()),
        value => {
            if let Some(number) = int_of(value) {
                let number = i64::try_from(number).map_err(|_| {
                    let text = "Python int too large to convert to SQLite INTEGER";
                    Error::new("builtins:OverflowError", text)
                })?;
                Value::Integer(number)
            } else if let Some(text) = text_of(value) {
                Value::Text(text)
            } else if ["datetime:datetime", "datetime:date"].contains(&value.class()) {
                Value::Text(value.to_text())
            } else {
                let class = class_name(value);
                let text =
                    format!("Error binding parameter {place}: type '{class}' is not supported");
                return Err(wrong_use(text));
            }
        }
    })
}

/// What makes the values of columns with text.
enum Texts {
    Text,
    Bytes,
    Function(Val, Caller),
}

/// The value of a column.
fn from_sql(value: ValueRef<'_>, column: &str, texts: &Texts) -> Result {
    Ok(match value {
        ValueRef::Null => Val::None,
        ValueRef::Integer(number) => number.into(),
        ValueRef::Real(number) => number.into(),
        ValueRef::Text(text) if matches!(texts, Texts::Bytes) => text.to_vec().into(),
        ValueRef::Text(text) if let Texts::Function(function, caller) = texts => {
            caller.call(function, Args::new([text.to_vec().into()]))?
        }
        ValueRef::Text(text) => std::str::from_utf8(text)
            .map_err(|_| {
                let shown = String::from_utf8_lossy(text);
                let text = "Could not decode to UTF-8 column";
                Error::new(
                    OPERATIONAL,
                    format!("{text} '{column}' with text '{shown}'"),
                )
            })?
            .into(),
        ValueRef::Blob(bytes) => bytes.to_vec().into(),
    })
}

/// The parameters of one run: by place, or by name.
enum Given {
    Places(Vec<Val>),
    Names(Arc<ferrmes_objects::Dict>),
}

impl Given {
    async fn of(value: Option<&Val>, world: &World) -> Result<Self> {
        Ok(match value {
            None => Self::Places(Vec::new()),
            Some(Val::Dict(names)) => Self::Names(Arc::clone(names)),
            Some(value @ (Val::Text(_) | Val::Bytes(_) | Val::Tuple(_) | Val::List(_))) => {
                Self::Places(world.items(value).await?)
            }
            Some(value) if world.has(value, "__getitem__").await => {
                Self::Places(world.items(value).await?)
            }
            Some(_) => return Err(wrong_use("parameters are of unsupported type")),
        })
    }

    fn bind(&self, statement: &mut Statement<'_>) -> Result<()> {
        let count = statement.parameter_count();
        if let Self::Places(values) = self
            && values.len() != count
        {
            let given = values.len();
            return Err(wrong_use(format!(
                "Incorrect number of bindings supplied. The current statement uses {count}, and there are {given} supplied."
            )));
        }
        for place in 1..=count {
            let value = match self {
                Self::Places(values) => values[place - 1].clone(),
                Self::Names(names) => {
                    let name = statement.parameter_name(place).ok_or_else(|| {
                        wrong_use(format!("Binding {place} has no name, but you supplied a dictionary (which has only names)."))
                    })?;
                    let name = name[1..].to_owned();
                    names.get(&name).ok_or_else(|| {
                        wrong_use(format!(
                            "You did not supply a value for binding parameter :{name}."
                        ))
                    })?
                }
            };
            statement
                .raw_bind_parameter(place, to_sql(&value, place)?)
                .map_err(error_of)?;
        }
        Ok(())
    }
}

/// Whether the text starts with a word that changes rows. Python starts a transaction for these.
fn changes_rows(sql: &str) -> bool {
    let mut rest = sql.trim_start();
    loop {
        rest = if let Some(comment) = rest.strip_prefix("--") {
            comment.split_once('\n').map_or("", |(_, rest)| rest)
        } else if let Some(comment) = rest.strip_prefix("/*") {
            comment.split_once("*/").map_or("", |(_, rest)| rest)
        } else {
            break;
        }
        .trim_start();
    }
    let word = rest.get(..6).unwrap_or_default();
    let words = ["INSERT", "UPDATE", "DELETE", "REPLAC"];
    words.iter().any(|known| word.eq_ignore_ascii_case(known))
}

/// What one `execute` gives.
struct Answer {
    names: Vec<String>,
    rows: VecDeque<Vec<Val>>,
    count: i64,
    last: i64,
}

fn run(
    connection: &Connection,
    isolation: Option<&str>,
    texts: &Texts,
    sql: &str,
    all: &[Given],
) -> Result<Answer> {
    let mut batch = Batch::new(connection, sql);
    let statement = batch.next().map_err(error_of)?;
    let last = || connection.last_insert_rowid();
    let Some(mut statement) = statement else {
        return Ok(Answer {
            names: Vec::new(),
            rows: VecDeque::new(),
            count: -1,
            last: last(),
        });
    };
    if !matches!(batch.next(), Ok(None)) {
        let text = "You can only execute one statement at a time.";
        return Err(wrong_use(text));
    }
    let is_change = changes_rows(sql);
    if let Some(isolation) = isolation
        && is_change
        && connection.is_autocommit()
    {
        let begin = format!("BEGIN {isolation}");
        connection.execute_batch(&begin).map_err(error_of)?;
    }
    let names: Vec<_> = statement.column_names().map(str::to_owned).collect();
    let mut rows = VecDeque::new();
    let mut count = if is_change { 0 } else { -1 };
    for given in all {
        given.bind(&mut statement)?;
        let mut found = statement.raw_query();
        while let Some(row) = found.next().map_err(error_of)? {
            let values = names.iter().enumerate();
            let values = values
                .map(|(place, name)| from_sql(row.get_ref(place).map_err(error_of)?, name, texts));
            rows.push_back(values.collect::<Result<_>>()?);
        }
        drop(found);
        if is_change {
            count += i64::try_from(connection.changes()).unwrap_or(i64::MAX);
        }
    }
    Ok(Answer {
        names,
        rows,
        count,
        last: last(),
    })
}

/// `sqlite3.Cursor`.
struct Cursor {
    database: Arc<Database>,
    row_factory: Mutex<Val>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    names: Option<Arc<[String]>>,
    rows: VecDeque<Vec<Val>>,
    count: Option<i64>,
    last: Option<i64>,
    is_closed: bool,
}

impl Object for Cursor {
    fn class(&self) -> &'static str {
        "sqlite3:Cursor"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let state = lock(&self.state);
        Some(match name {
            "rowcount" => state.count.unwrap_or(-1).into(),
            "lastrowid" => state.last.map_or(Val::None, Val::from),
            "arraysize" => 1.into(),
            "connection" => Val::Object(Arc::clone(&self.database) as _),
            "row_factory" => lock(&self.row_factory).clone(),
            "description" => state.names.as_ref().map_or(Val::None, |names| {
                Val::tuple(names.iter().map(|name| {
                    let nothing = std::iter::repeat_n(Val::None, 6);
                    Val::tuple(std::iter::once(name.as_str().into()).chain(nothing))
                }))
            }),
            _ => return None,
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        if name == "row_factory" {
            *lock(&self.row_factory) = value;
        }
        name == "row_factory"
    }
}

impl Cursor {
    fn of(database: &Arc<Database>) -> Arc<Self> {
        Arc::new(Self {
            database: Arc::clone(database),
            row_factory: Mutex::new(lock(&database.row_factory).clone()),
            state: Mutex::default(),
        })
    }

    async fn execute(
        self: &Arc<Self>,
        sql: &Val,
        all: Vec<Given>,
        is_many: bool,
        world: &World,
    ) -> Result<()> {
        let sql = sql.text().ok_or_else(|| {
            let class = class_name(sql);
            type_error(format!("execute() argument 1 must be str, not {class}"))
        })?;
        if lock(&self.state).is_closed {
            return Err(wrong_use("Cannot operate on a closed cursor."));
        }
        if is_many && !changes_rows(sql) {
            let text = "executemany() can only execute DML statements.";
            return Err(wrong_use(text));
        }
        let factory = lock(&self.database.text_factory).clone();
        let texts = match world.name_of(&factory).as_deref() {
            Some("builtins:str") => Texts::Text,
            Some("builtins:bytes") => Texts::Bytes,
            _ => Texts::Function(factory, world.caller()),
        };
        let (own, sql) = (Arc::clone(self), sql.to_owned());
        apart(move || {
            let last = lock(&own.state).last;
            *lock(&own.state) = State {
                last,
                ..State::default()
            };
            let isolation = lock(&own.database.isolation).clone();
            let isolation = isolation.as_deref();
            let answer = own
                .database
                .with(|connection| run(connection, isolation, &texts, &sql, &all))?;
            let mut state = lock(&own.state);
            state.names = (!answer.names.is_empty()).then(|| answer.names.into());
            state.rows = answer.rows;
            state.count = Some(answer.count);
            if !is_many {
                state.last = Some(answer.last);
            }
            Ok(())
        })
        .await
    }

    /// The next row as `row_factory` makes it.
    async fn next(self: &Arc<Self>, world: &World) -> Result<Option<Val>> {
        if lock(&self.state).is_closed {
            return Err(wrong_use("Cannot operate on a closed cursor."));
        }
        self.database.with(|_| Ok(()))?;
        let next = {
            let mut state = lock(&self.state);
            let row = state.rows.pop_front();
            row.map(|row| (row, state.names.clone()))
        };
        let Some((row, names)) = next else {
            return Ok(None);
        };
        let factory = lock(&self.row_factory).clone();
        if factory.is_none() {
            return Ok(Some(Val::tuple(row)));
        }
        if world.name_of(&factory).as_deref() == Some(ROW) {
            let names = names.unwrap_or_default();
            return Ok(Some(Val::object(Row { names, items: row })));
        }
        let own: Arc<dyn Object> = Arc::clone(self) as _;
        let args = Args::new([Val::Object(own), Val::tuple(row)]);
        world.call(&factory, "__call__", args).await.map(Some)
    }

    async fn rows(self: &Arc<Self>, most: Option<usize>, world: &World) -> Result {
        let mut rows = Vec::new();
        while most.is_none_or(|most| rows.len() < most)
            && let Some(row) = self.next(world).await?
        {
            rows.push(row);
        }
        Ok(rows.into_iter().collect())
    }
}

/// `sqlite3.Row`: a tuple whose things have the names of the columns.
struct Row {
    names: Arc<[String]>,
    items: Vec<Val>,
}

impl Object for Row {
    fn class(&self) -> &'static str {
        ROW
    }

    fn has(&self, name: &str) -> bool {
        ["__getitem__", "__iter__", "__len__", "keys"].contains(&name)
    }

    fn key(&self) -> Option<Val> {
        let names = self.names.iter().map(|name| Val::from(name.as_str()));
        let items = Val::tuple(self.items.clone());
        Some(Val::tuple([ROW.into(), Val::tuple(names), items]))
    }

    fn is_true(&self) -> bool {
        !self.items.is_empty()
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "keys" => {
                    let names = self.names.iter().map(|name| Val::from(name.as_str()));
                    names.collect()
                }
                "__iter__" => over(self.items.clone()),
                "__len__" => self.items.len().into(),
                "__getitem__" => {
                    let wrong = |text| Error::new("builtins:IndexError", text);
                    let key = args.need(0, "key")?;
                    if let Some(key) = key.text() {
                        let mut names = self.names.iter();
                        let place = names.position(|name| name.eq_ignore_ascii_case(key));
                        let item = place.and_then(|place| self.items.get(place));
                        return item.cloned().ok_or_else(|| wrong("No item with that key"));
                    }
                    let items = Val::tuple(self.items.clone());
                    if int_of(key).is_none() && key.class() != "builtins:slice" {
                        return Err(wrong("Index must be int or string"));
                    }
                    operator::item(&items, key, world).await?
                }
                _ => return Err(Error::no_field(ROW, name)),
            })
        })
    }
}

fn row(args: &Args) -> Result {
    let cursor = args.need(0, "cursor")?;
    let cursor = cursor.as_object::<Cursor>().ok_or_else(|| {
        let class = class_name(cursor);
        type_error(format!(
            "Row() argument 1 must be sqlite3.Cursor, not {class}"
        ))
    })?;
    let names = lock(&cursor.state).names.clone().unwrap_or_default();
    let items = crate::record::items_of(args.need(1, "data")?).unwrap_or_default();
    Ok(Val::object(Row { names, items }))
}

/// The cursor of a method: its own object, or a new one for the methods of a connection.
fn cursor_of(args: &Args) -> Result<Arc<Cursor>> {
    match args.me::<Database>() {
        Ok(database) => {
            database.with(|_| Ok(()))?;
            Ok(Cursor::of(&database))
        }
        Err(_) => args.me::<Cursor>(),
    }
}

async fn execute(args: Args, world: &World) -> Result {
    let cursor = cursor_of(&args)?;
    let given = Given::of(args.get(2, "parameters"), world).await?;
    let sql = args.need(1, "sql")?;
    cursor.execute(sql, vec![given], false, world).await?;
    Ok(Val::Object(cursor))
}

async fn execute_many(args: Args, world: &World) -> Result {
    let cursor = cursor_of(&args)?;
    let mut all = Vec::new();
    for given in world.items(args.need(2, "parameters")?).await? {
        all.push(Given::of(Some(&given), world).await?);
    }
    cursor
        .execute(args.need(1, "sql")?, all, true, world)
        .await?;
    Ok(Val::Object(cursor))
}

async fn execute_script(args: Args, _: &World) -> Result {
    let cursor = cursor_of(&args)?;
    let sql = args.text(1, "sql_script")?.to_owned();
    let database = Arc::clone(&cursor.database);
    apart(move || {
        database.end("COMMIT")?;
        database.with(|connection| {
            let mut batch = Batch::new(connection, &sql);
            while let Some(mut statement) = batch.next().map_err(error_of)? {
                let mut rows = statement.raw_query();
                while rows.next().map_err(error_of)?.is_some() {}
            }
            Ok(())
        })
    })
    .await?;
    Ok(Val::Object(cursor))
}

/// The end of `with connection:`.
fn leave(args: &Args) -> Result<bool> {
    let database = args.me::<Database>()?;
    let is_good = args.items.get(1).is_none_or(Val::is_none);
    if !is_good {
        database.end("ROLLBACK")?;
        return Ok(false);
    }
    if let Err(error) = database.end("COMMIT") {
        database.end("ROLLBACK")?;
        return Err(error);
    }
    Ok(false)
}

fn close(args: &Args) -> Result<()> {
    if let Ok(cursor) = args.me::<Cursor>() {
        *lock(&cursor.state) = State {
            is_closed: true,
            ..State::default()
        };
        return Ok(());
    }
    let connection = lock(&args.me::<Database>()?.connection).take();
    match connection.map(Connection::close) {
        Some(Err((_, error))) => Err(error_of(error)),
        _ => Ok(()),
    }
}

/// `connection.create_function(name, narg, func, *, deterministic=False)`. `None` takes the function away.
async fn create_function(args: Args, world: &World) -> Result<()> {
    let caller = world.caller();
    apart(move || {
        let name = args.text(1, "name")?.to_owned();
        let count = args.whole(2, "narg")?.unwrap_or(-1);
        let count = i32::try_from(count).unwrap_or(-1);
        let database = args.me::<Database>()?;
        let Some(function) = args.get(3, "func").cloned() else {
            return database.with(|connection| {
                connection
                    .remove_function(name.as_str(), count)
                    .map_err(error_of)
            });
        };
        let mut flags = FunctionFlags::SQLITE_UTF8;
        flags.set(
            FunctionFlags::SQLITE_DETERMINISTIC,
            args.named("deterministic").is_some_and(Val::is_true),
        );
        let work = move |given: &rusqlite::functions::Context<'_>| {
            let values =
                (0..given.len()).map(|place| from_sql(given.get_raw(place), "", &Texts::Text));
            let values = values.collect::<Result<Vec<_>>>()?;
            to_sql(&caller.call(&function, Args::new(values))?, 0)
        };
        let work = move |given: &mut rusqlite::functions::Context<'_>| {
            work(given).map_err(|error| {
                tracing::debug!(%error, "a function for SQLite ended with an error");
                Failure::UserFunctionError("user-defined function raised exception".into())
            })
        };
        database.with(|connection| {
            let done = connection.create_scalar_function(name.as_str(), count, flags, work);
            done.map_err(error_of)
        })
    })
    .await
}

/// `connection.set_progress_handler(handler, n)`: the work of the database stops when `handler()` is true.
async fn set_progress_handler(args: Args, world: &World) -> Result<()> {
    let caller = world.caller();
    apart(move || {
        let steps = args.whole(2, "n")?.unwrap_or_default();
        let steps = i32::try_from(steps).unwrap_or(i32::MAX);
        let handler = args.get(1, "progress_handler").cloned();
        let handler = handler.map(|function| {
            move || match caller.call(&function, Args::default()) {
                Ok(answer) => answer.is_true(),
                Err(error) => {
                    tracing::debug!(%error, "the progress handler for SQLite ended with an error");
                    true
                }
            }
        });
        let database = args.me::<Database>()?;
        let mut connection = lock(&database.connection);
        let connection = connection.as_mut().ok_or_else(closed)?;
        connection
            .progress_handler(steps, handler)
            .map_err(error_of)
    })
    .await
}

/// `source.backup(target, *, pages=-1, progress=None, name="main", sleep=0.250)`.
async fn backup(args: Args, world: &World) -> Result<()> {
    let caller = world.caller();
    apart(move || {
        let source = args.me::<Database>()?;
        let target = args.need(1, "target")?;
        let target = target.as_object::<Database>().ok_or_else(|| {
            let class = class_name(target);
            type_error(format!(
                "backup() argument 1 must be sqlite3.Connection, not {class}"
            ))
        })?;
        if Arc::ptr_eq(&source, &target) {
            return Err(value_error("target cannot be the same connection instance"));
        }
        let pages = args.named("pages").and_then(Val::int).unwrap_or(-1);
        let pages = i32::try_from(pages)
            .ok()
            .filter(|pages| *pages != 0)
            .unwrap_or(-1);
        let progress = args
            .named("progress")
            .filter(|function| !function.is_none());
        let rest = args
            .named("sleep")
            .and_then(crate::arguments::number_of)
            .unwrap_or(0.25);
        let rest = Duration::try_from_secs_f64(rest).unwrap_or_default();
        let name = args.named("name").and_then(Val::text).unwrap_or("main");
        // Always in the same order, so that two copies at once do not wait for each other.
        let (own, other);
        let (from, mut to) = if Arc::as_ptr(&source) < Arc::as_ptr(&target) {
            own = lock(&source.connection);
            other = lock(&target.connection);
            (own, other)
        } else {
            other = lock(&target.connection);
            own = lock(&source.connection);
            (own, other)
        };
        let from = from.as_ref().ok_or_else(closed)?;
        let to = to.as_mut().ok_or_else(closed)?;
        if !to.is_autocommit() {
            return Err(Error::new(OPERATIONAL, "target is in transaction"));
        }
        let work = Backup::new_with_names(from, name, to, "main").map_err(error_of)?;
        loop {
            let step = work.step(pages);
            let code = match &step {
                Ok(StepResult::Done) => ffi::SQLITE_DONE,
                Ok(StepResult::Busy) => ffi::SQLITE_BUSY,
                Ok(StepResult::Locked) => ffi::SQLITE_LOCKED,
                Ok(_) => ffi::SQLITE_OK,
                Err(Failure::SqliteFailure(error, _)) => error.extended_code,
                Err(_) => ffi::SQLITE_ERROR,
            };
            if let Some(function) = progress {
                let now = work.progress();
                let args = [code.into(), now.remaining.into(), now.pagecount.into()];
                caller.call(function, Args::new(args))?;
            }
            match step.map_err(error_of)? {
                StepResult::Done => return Ok(()),
                StepResult::Busy | StepResult::Locked => std::thread::sleep(rest),
                _ => {}
            }
        }
    })
    .await
}

fn closed() -> Error {
    wrong_use("Cannot operate on a closed database.")
}

/// `connection.setconfig(op, enable=True)`.
fn set_config(args: &Args) -> Result<()> {
    let setting = setting_of(args.whole(1, "op")?.unwrap_or_default().into())?;
    let is_on = args.flag(2, "enable", true);
    let database = args.me::<Database>()?;
    database.with(|connection| {
        let is_now = connection.set_db_config(setting, is_on).map_err(error_of)?;
        if is_now == is_on {
            Ok(())
        } else {
            Err(Error::new(OPERATIONAL, "Unable to set config"))
        }
    })
}

fn get_config(args: &Args) -> Result<bool> {
    let setting = setting_of(args.whole(1, "op")?.unwrap_or_default().into())?;
    let database = args.me::<Database>()?;
    database.with(|connection| connection.db_config(setting).map_err(error_of))
}

/// `sqlite3.complete_statement`: whether the text ends with a whole statement. The states and the words are those of
/// `sqlite3_complete`, which the crate does not have: a trigger ends only with `;END;`.
fn is_complete(sql: &str) -> bool {
    #[derive(Clone, Copy, PartialEq)]
    enum Word {
        End,
        Space,
        Other,
        Explain,
        Create,
        Temp,
        Trigger,
        EndWord,
    }
    // Rows: before the first word, start, normal, explain, create, trigger, semicolon, end.
    const NEXT: [[usize; 8]; 8] = [
        [1, 0, 2, 3, 4, 2, 2, 2],
        [1, 1, 2, 3, 4, 2, 2, 2],
        [1, 2, 2, 2, 2, 2, 2, 2],
        [1, 3, 3, 2, 4, 2, 2, 2],
        [1, 4, 2, 2, 2, 4, 5, 2],
        [6, 5, 5, 5, 5, 5, 5, 5],
        [6, 6, 5, 5, 5, 5, 5, 7],
        [1, 7, 5, 5, 5, 5, 5, 5],
    ];
    let mut state = 0;
    let mut rest = sql;
    while let Some(first) = rest.chars().next() {
        let after = |start: usize, end: &str| {
            let found = rest[start..].find(end);
            found.map(|place| &rest[start + place + end.len()..])
        };
        let word;
        (word, rest) = match first {
            ';' => (Word::End, &rest[1..]),
            ' ' | '\r' | '\t' | '\n' | '\x0c' => (Word::Space, &rest[1..]),
            '/' if rest.starts_with("/*") => match after(2, "*/") {
                Some(rest) => (Word::Space, rest),
                None => return false,
            },
            '-' if rest.starts_with("--") => match after(2, "\n") {
                Some(rest) => (Word::Space, rest),
                None => return state == 1,
            },
            '[' => match after(1, "]") {
                Some(rest) => (Word::Other, rest),
                None => return false,
            },
            '`' | '"' | '\'' => match after(1, &first.to_string()) {
                Some(rest) => (Word::Other, rest),
                None => return false,
            },
            _ => {
                let is_letter = |sign: char| {
                    sign.is_ascii_alphanumeric() || sign == '_' || sign == '$' || !sign.is_ascii()
                };
                if is_letter(first) {
                    let end = rest.find(|sign| !is_letter(sign)).unwrap_or(rest.len());
                    let word = match rest[..end].to_ascii_lowercase().as_str() {
                        "create" => Word::Create,
                        "trigger" => Word::Trigger,
                        "temp" | "temporary" => Word::Temp,
                        "end" => Word::EndWord,
                        "explain" => Word::Explain,
                        _ => Word::Other,
                    };
                    (word, &rest[end..])
                } else {
                    (Word::Other, &rest[first.len_utf8()..])
                }
            }
        };
        state = NEXT[state][word as usize];
    }
    state == 1
}

/// The names, the numbers of the errors, and the settings.
pub(crate) static ALL: [Names; 3] = [NAMES, CODES, SETTINGS];

static NAMES: Names = &[
    ("sqlite3:Warning", Native::Error(&["builtins:Exception"])),
    (ERROR, Native::Error(&["builtins:Exception"])),
    (INTERFACE, Native::Error(&[ERROR])),
    (DATABASE, Native::Error(&[ERROR])),
    ("sqlite3:InternalError", Native::Error(&[DATABASE])),
    (OPERATIONAL, Native::Error(&[DATABASE])),
    (PROGRAMMING, Native::Error(&[DATABASE])),
    ("sqlite3:IntegrityError", Native::Error(&[DATABASE])),
    ("sqlite3:DataError", Native::Error(&[DATABASE])),
    ("sqlite3:NotSupportedError", Native::Error(&[DATABASE])),
    ("sqlite3:sqlite_version", value!(rusqlite::version())),
    (
        "sqlite3:sqlite_version_info",
        value!(Val::tuple(rusqlite::version().split('.').map(|part| {
            part.parse::<i64>().unwrap_or_default().into()
        }))),
    ),
    (
        "sqlite3:complete_statement",
        quick!(|args: &Args| Ok::<_, Error>(is_complete(args.text(0, "statement")?))),
    ),
    ("sqlite3:connect", calls!(connect)),
    ("_sqlite3:connect", Native::Same("sqlite3:connect")),
    (CONNECTION, class!(&[], crate::forms::calling!(connect))),
    ("sqlite3:Connection.__init__", calls!(init)),
    ("sqlite3:Connection.backup", calls!(backup)),
    (
        "sqlite3:Connection.create_function",
        calls!(create_function),
    ),
    (
        "sqlite3:Connection.set_progress_handler",
        calls!(set_progress_handler),
    ),
    ("sqlite3:Connection.setconfig", slow!(set_config)),
    ("sqlite3:Connection.getconfig", slow!(get_config)),
    (
        "sqlite3:Connection.interrupt",
        quick!(|args: &Args| {
            args.me::<Database>()?.interrupt.interrupt();
            Ok::<_, Error>(())
        }),
    ),
    ("sqlite3:Connection.execute", calls!(execute)),
    ("sqlite3:Connection.executemany", calls!(execute_many)),
    ("sqlite3:Connection.executescript", calls!(execute_script)),
    (
        "sqlite3:Connection.cursor",
        quick!(|args: &Args| Ok::<_, Error>(Val::Object(cursor_of(args)?))),
    ),
    (
        "sqlite3:Connection.commit",
        slow!(|args: &Args| args.me::<Database>()?.end("COMMIT")),
    ),
    (
        "sqlite3:Connection.rollback",
        slow!(|args: &Args| args.me::<Database>()?.end("ROLLBACK")),
    ),
    ("sqlite3:Connection.close", slow!(close)),
    (
        "sqlite3:Connection.__enter__",
        quick!(|args: &Args| Ok::<_, Error>(args.items.first().cloned())),
    ),
    ("sqlite3:Connection.__exit__", slow!(leave)),
    (
        "sqlite3:Cursor",
        class!(
            &[],
            quickly!(|args: &Args| Ok::<_, Error>(Val::Object(cursor_of(args)?)))
        ),
    ),
    ("sqlite3:Cursor.execute", calls!(execute)),
    ("sqlite3:Cursor.executemany", calls!(execute_many)),
    ("sqlite3:Cursor.executescript", calls!(execute_script)),
    (
        "sqlite3:Cursor.fetchone",
        calls!(async |args: Args, world: &World| args.me::<Cursor>()?.next(world).await),
    ),
    (
        "sqlite3:Cursor.fetchall",
        calls!(async |args: Args, world: &World| args.me::<Cursor>()?.rows(None, world).await),
    ),
    (
        "sqlite3:Cursor.fetchmany",
        calls!(async |args: Args, world: &World| {
            let size = args.whole(1, "size")?.unwrap_or(1);
            let size = usize::try_from(size).unwrap_or_default();
            args.me::<Cursor>()?.rows(Some(size), world).await
        }),
    ),
    (
        "sqlite3:Cursor.__next__",
        calls!(async |args: Args, world: &World| {
            let row = args.me::<Cursor>()?.next(world).await?;
            row.ok_or_else(|| Error::with_args("builtins:StopIteration", Vec::new()))
        }),
    ),
    (
        "sqlite3:Cursor.__iter__",
        quick!(|args: &Args| Ok::<_, Error>(args.items.first().cloned())),
    ),
    ("sqlite3:Cursor.close", quick!(close)),
    (ROW, class!(&[], quickly!(row))),
];
