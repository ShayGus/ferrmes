use ferrmes_yaml::Yaml;
use pyo3::{
    prelude::*,
    types::{PyBool, PyDict, PyFloat, PyInt, PyList, PyString, PyTuple},
};

/// The value for Python that `ruamel.yaml` gives to Hermes. The place where a list or a map holds itself is empty.
pub(crate) fn object(value: &Yaml) -> PyResult<Py<PyAny>> {
    Python::attach(|python| Ok(to_python(python, value)?.unbind()))
}

fn to_python<'py>(python: Python<'py>, value: &Yaml) -> PyResult<Bound<'py, PyAny>> {
    let from_text = |class| {
        let class = python.import("datetime")?.getattr(class)?;
        class.call_method1("fromisoformat", (value.to_text(),))
    };
    Ok(match value {
        Yaml::Null => python.None().into_bound(python),
        Yaml::Bool(value) => PyBool::new(python, *value).to_owned().into_any(),
        Yaml::Integer(digits) => python.get_type::<PyInt>().call1((digits,))?,
        Yaml::Float(number) => PyFloat::new(python, *number).into_any(),
        Yaml::Text(text) => PyString::new(python, text).into_any(),
        Yaml::Date(_) => from_text("date")?,
        Yaml::Time(_) => from_text("datetime")?,
        Yaml::List(items) => PyList::new(python, all(python, items)?)?.into_any(),
        Yaml::Map(pairs) => {
            let map = PyDict::new(python);
            for (key, value) in pairs {
                let key = match key {
                    Yaml::List(items) => PyTuple::new(python, all(python, items)?)?.into_any(),
                    key => to_python(python, key)?,
                };
                map.set_item(key, to_python(python, value)?)?;
            }
            map.into_any()
        }
        Yaml::ListAgain => PyList::empty(python).into_any(),
        Yaml::MapAgain => PyDict::new(python).into_any(),
    })
}

fn all<'py>(python: Python<'py>, items: &[Yaml]) -> PyResult<Vec<Bound<'py, PyAny>>> {
    items.iter().map(|item| to_python(python, item)).collect()
}
