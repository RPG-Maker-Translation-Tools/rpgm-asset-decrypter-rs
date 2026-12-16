# C API examples

With the library [installed](../README.md#installation), run from `capi/`.

## [`basic.c`](basic.c)

Recover a PNG and encrypt it again for a project with an empty key.

```sh
cc -std=c17 examples/basic.c $(pkg-config --cflags --libs rpgmasd) -o basic
./basic image.rpgmvp image.png converted.rpgmvp
```
