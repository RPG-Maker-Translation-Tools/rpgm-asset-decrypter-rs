# Python tests

[`test_bindings.py`](test_bindings.py) checks the installed package: constants and types, real assets, buffers and streaming, errors and copies, and large payloads.

Run from the repository root, in an active virtual environment.

```sh
maturin develop -m python/Cargo.toml --profile python-dev
python -m unittest discover -s python/tests
```
