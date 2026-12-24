//! `bytearray`: bytes that can change.

use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;

use crate::{Args, Error, Object, Result, Val, World, builtins, types, value::lock};

pub(crate) struct ByteArray(Mutex<Vec<u8>>);

const CHANGES: [&str; 5] = ["__bytes__", "__iadd__", "append", "clear", "extend"];

impl ByteArray {
    pub(crate) async fn make(args: &Args, world: &World) -> Result {
        let bytes = builtins::bytes(args, world).await?;
        let bytes = bytes.bytes().unwrap_or_default().to_vec();
        Ok(Val::object(Self(Mutex::new(bytes))))
    }

    pub(crate) fn is_empty(&self) -> bool {
        lock(&self.0).is_empty()
    }

    /// The bytes that it has now. They do all that does not change it.
    fn now(&self) -> Val {
        lock(&self.0).clone().into()
    }
}

impl Object for ByteArray {
    fn class(&self) -> &'static str {
        "builtins:bytearray"
    }

    fn has(&self, name: &str) -> bool {
        CHANGES.contains(&name) || types::has(&self.now(), name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "__bytes__" => Ok(self.now()),
                "__iadd__" | "extend" => {
                    let more = Args::new([args.need(0, "iterable_of_ints")?.clone()]);
                    let more = builtins::bytes(&more, world).await?;
                    lock(&self.0).extend(more.bytes().unwrap_or_default());
                    Ok(if name == "extend" {
                        Val::None
                    } else {
                        Val::Object(self)
                    })
                }
                "append" => {
                    let byte = args.need(0, "item")?.int();
                    let byte = byte.and_then(|byte| u8::try_from(byte).ok());
                    let byte = byte.ok_or_else(|| {
                        Error::new("builtins:ValueError", "byte must be in range(0, 256)")
                    })?;
                    lock(&self.0).push(byte);
                    Ok(Val::None)
                }
                "clear" => {
                    lock(&self.0).clear();
                    Ok(Val::None)
                }
                _ => world.call(&self.now(), name, args).await,
            }
        })
    }

    fn repr(&self) -> Option<String> {
        Some(format!("bytearray({})", self.now().repr()))
    }
}
