use std::fmt;

use ferrmes_types::{Wtf8, Wtf8Buf};
use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyBytes, PyString},
};

/// What a plugin gives where Hermes expects a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Text(Wtf8Buf),
    /// Another value, such as the number of `name: 7`. `text` is `str(value)`.
    Other {
        class: String,
        text: Wtf8Buf,
    },
}

impl Value {
    #[must_use]
    pub fn text(&self) -> &Wtf8 {
        let (Self::Text(text) | Self::Other { text, .. }) = self;
        text
    }
}

/// Shows U+FFFD for each half of a surrogate pair.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.text().fmt(f)
    }
}

/// Takes the answer of `shown` in `loader.py`.
impl<'py> FromPyObject<'_, 'py> for Value {
    type Error = PyErr;

    fn extract(value: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        let (class, PythonText(text)) = value.extract::<(Option<String>, PythonText)>()?;
        Ok(match class {
            Some(class) => Self::Other { class, text },
            None => Self::Text(text),
        })
    }
}

/// A text of Python. `String` refuses one that has half of a surrogate pair, and each plugin can give such a text.
pub(crate) struct PythonText(pub(crate) Wtf8Buf);

impl<'py> FromPyObject<'_, 'py> for PythonText {
    type Error = PyErr;

    fn extract(text: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        // The method of `str` itself, because a class of a plugin can have another `encode`.
        let bytes = text
            .py()
            .get_type::<PyString>()
            .call_method1("encode", (text, "utf-8", "surrogatepass"))?;
        Wtf8Buf::from_bytes(bytes.extract()?)
            .map(Self)
            .map_err(|_| PyValueError::new_err("the text of Python has no WTF-8 form"))
    }
}

impl<'py> IntoPyObject<'py> for &PythonText {
    type Target = PyAny;
    type Output = Bound<'py, PyAny>;
    type Error = PyErr;

    fn into_pyobject(self, python: Python<'py>) -> PyResult<Self::Output> {
        PyBytes::new(python, self.0.as_bytes()).call_method1("decode", ("utf-8", "surrogatepass"))
    }
}
