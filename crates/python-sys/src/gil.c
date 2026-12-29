#define Py_BUILD_CORE
#include <Python.h>
#include "pycore_interp_structs.h"

int ferrmes_gil_is_held(void) {
    const struct _gil_runtime_state *gil = PyInterpreterState_Main()->ceval.gil;
    return _Py_atomic_load_int_relaxed(&gil->locked) > 0;
}
