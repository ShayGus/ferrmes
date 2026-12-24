//! The names of the Python library and of the modules of Hermes that Rust makes itself.

use ferrmes_objects::{Args, Names, Native, Result, Val, World};
use futures_util::future::BoxFuture;

use super::{
    bot, build, handlers,
    made::{Made, class_of},
    no_method, request,
};

/// The constructor of a class that Hermes makes objects of.
fn made<const PLACE: usize>(args: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move { Made::make(class_of(PLACE), args) })
}

/// A class that only the library makes objects of.
fn never(_: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async { Err(no_method("telegram", "__call__")) })
}

const fn thing(bases: &'static [&'static str]) -> Native {
    Native::Class { bases, make: never }
}

/// The kinds of updates that the bot wants: all.
const UPDATES: [&str; 25] = [
    "message",
    "edited_message",
    "channel_post",
    "edited_channel_post",
    "inline_query",
    "chosen_inline_result",
    "callback_query",
    "shipping_query",
    "pre_checkout_query",
    "poll",
    "poll_answer",
    "my_chat_member",
    "chat_member",
    "chat_join_request",
    "chat_boost",
    "removed_chat_boost",
    "message_reaction",
    "message_reaction_count",
    "business_connection",
    "business_message",
    "edited_business_message",
    "deleted_business_messages",
    "purchased_paid_media",
    "managed_bot",
    "guest_message",
];

fn updates() -> Val {
    UPDATES.into_iter().collect()
}

/// Names that a module of Hermes also has, because it imports them from the library.
macro_rules! names {
    ($($name:literal $(| $also:literal)* => $native:expr,)*) => {
        &[$(($name, $native), $(($also, $native),)*)*]
    };
}

/// A class with its constructor.
macro_rules! class {
    ($place:literal) => {
        Native::Class {
            bases: &["telegram:TelegramObject"],
            make: made::<$place>,
        }
    };
}

/// All names of this package.
pub const NAMES: Names = names! {
    "telegram:InlineKeyboardButton" | "plugins.platforms.telegram.adapter:InlineKeyboardButton" => class!(0),
    "telegram:InlineKeyboardMarkup" | "plugins.platforms.telegram.adapter:InlineKeyboardMarkup" => class!(1),
    "telegram:LinkPreviewOptions" | "plugins.platforms.telegram.adapter:LinkPreviewOptions" => class!(2),
    "telegram:BotCommand" => class!(3),
    "telegram:BotCommandScopeDefault" => class!(4),
    "telegram:BotCommandScopeAllPrivateChats" => class!(5),
    "telegram:BotCommandScopeAllGroupChats" => class!(6),
    "telegram:BotCommandScopeChat" => class!(7),
    "telegram:InlineQueryResultArticle" => class!(8),
    "telegram:InputTextMessageContent" => class!(9),
    "telegram:InputMediaPhoto" => class!(10),
    "telegram:ForceReply" => class!(11),
    "telegram:Bot" | "plugins.platforms.telegram.adapter:Bot" => Native::Class {
        bases: &[],
        make: |args, _| Box::pin(async move { bot::make(&args) }),
    },
    "telegram.ext:ExtBot" => thing(&["telegram:Bot"]),
    "telegram:TelegramObject" => thing(&[]),
    "telegram:MaybeInaccessibleMessage" => thing(&["telegram:TelegramObject"]),
    "telegram:Message" | "plugins.platforms.telegram.adapter:Message" => {
        thing(&["telegram:MaybeInaccessibleMessage"])
    },
    "telegram:Update" | "plugins.platforms.telegram.adapter:Update"
        | "plugins.platforms.telegram.update_admission:Update" => thing(&["telegram:TelegramObject"]),
    "telegram:Update.ALL_TYPES" | "plugins.platforms.telegram.adapter:Update.ALL_TYPES" => {
        Native::Value(updates)
    },
    "telegram.ext:Application.builder" | "plugins.platforms.telegram.adapter:Application.builder" => {
        Native::Function(|_, _| Box::pin(async { Ok(build::builder()) }))
    },
    "telegram.ext:Application" => thing(&[]),
    "plugins.platforms.telegram.update_admission:TelegramApplication" => {
        thing(&["telegram.ext:Application"])
    },
    "plugins.platforms.telegram.update_admission:PerChatUpdateProcessor" => Native::Class {
        bases: &[],
        make: |args, _| Box::pin(async move { build::lanes(&args) }),
    },
    "plugins.platforms.telegram.adapter:TelegramAdapter._register_handlers" => {
        Native::Function(|args, world| Box::pin(handlers::register(args, world)))
    },
    "plugins.platforms.telegram.adapter:TelegramAdapter._instrument_polling_request" => {
        Native::Function(|args, world| Box::pin(async move { request::watch(&args, world) }))
    },
    "plugins.platforms.telegram.telegram_network:build_ptb_requests" => {
        Native::Function(|args, world| Box::pin(build::requests(args, world)))
    },
    "plugins.platforms.telegram.telegram_network:_classic_key_exchange_context" => {
        Native::Function(|_, _| Box::pin(async { Ok(build::classic()) }))
    },
    "telegram.constants:ParseMode.HTML" | "plugins.platforms.telegram.adapter:ParseMode.HTML" => {
        Native::Value(|| "HTML".into())
    },
    "telegram.constants:ParseMode.MARKDOWN_V2"
        | "plugins.platforms.telegram.adapter:ParseMode.MARKDOWN_V2" => {
        Native::Value(|| "MarkdownV2".into())
    },
    "telegram.constants:ChatType.PRIVATE" | "plugins.platforms.telegram.adapter:ChatType.PRIVATE" => {
        Native::Value(|| "private".into())
    },
    "telegram.constants:ChatType.GROUP" | "plugins.platforms.telegram.adapter:ChatType.GROUP" => {
        Native::Value(|| "group".into())
    },
    "telegram.constants:ChatType.SUPERGROUP"
        | "plugins.platforms.telegram.adapter:ChatType.SUPERGROUP" => {
        Native::Value(|| "supergroup".into())
    },
    "telegram.constants:ChatType.CHANNEL" | "plugins.platforms.telegram.adapter:ChatType.CHANNEL" => {
        Native::Value(|| "channel".into())
    },
    "plugins.platforms.telegram.adapter:TELEGRAM_AVAILABLE" => Native::Value(|| true.into()),
    "telegram.ext:ApplicationHandlerStop" => Native::Error(&["builtins:Exception"]),
    "telegram.error:TelegramError" => Native::Error(&["builtins:Exception"]),
    "telegram.error:Forbidden" => Native::Error(&["telegram.error:TelegramError"]),
    "telegram.error:InvalidToken" => Native::Error(&["telegram.error:TelegramError"]),
    "telegram.error:EndPointNotFound" => Native::Error(&["telegram.error:TelegramError"]),
    "telegram.error:NetworkError" => Native::Error(&["telegram.error:TelegramError"]),
    "telegram.error:BadRequest" => Native::Error(&["telegram.error:NetworkError"]),
    "telegram.error:TimedOut" => Native::Error(&["telegram.error:NetworkError"]),
    "telegram.error:ChatMigrated" => Native::Error(&["telegram.error:TelegramError"]),
    "telegram.error:RetryAfter" => Native::Error(&["telegram.error:TelegramError"]),
    "telegram.error:Conflict" => Native::Error(&["telegram.error:TelegramError"]),
};
