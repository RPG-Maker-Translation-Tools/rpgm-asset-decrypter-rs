#include <rpgmasd/rpgmasd.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint8_t* read_file(const char* path, size_t* size) {
    FILE* file = fopen(path, "rb");
    if (!file)
        return NULL;
    long length = fseek(file, 0, SEEK_END) == 0 ? ftell(file) : -1;
    uint8_t* bytes = NULL;
    if (length > 0 && fseek(file, 0, SEEK_SET) == 0) {
        *size = (size_t)length;
        bytes = malloc(*size);
        if (bytes && fread(bytes, 1, *size, file) != *size) {
            free(bytes);
            bytes = NULL;
        }
    }
    fclose(file);
    return bytes;
}

static bool save(const char* path, const uint8_t* bytes, size_t size) {
    FILE* file = fopen(path, "wbx");
    if (!file)
        return false;
    bool ok = !size || fwrite(bytes, 1, size, file) == size;
    return fclose(file) == 0 && ok;
}

static bool convert(uint8_t* bytes, size_t size, const char* png, const char* asset) {
    uint8_t header[RPGMASD_HEADER_LENGTH];
    if (size < sizeof header + 16 || rpgmasd_header(header) != RPGMASD_STATUS_OK ||
        memcmp(bytes, header, sizeof header) != 0)
        return false;
    if (rpgmasd_decrypt_asset_in_place(bytes, size, RPGMASD_FILE_TYPE_PNG) != RPGMASD_STATUS_OK)
        return false;

    uint8_t* plain = bytes + sizeof header;
    size_t length = size - sizeof header;
    if (memcmp(plain, "\x89PNG\r\n\x1a\n", 8) != 0 || !save(png, plain, length))
        return false;

    // Reuse the original header and encrypt the payload for a project with an empty key.
    if (rpgmasd_encrypt_asset_in_place(plain, length, rpgmasd_default_key()) != RPGMASD_STATUS_OK)
        return false;
    return save(asset, bytes, size);
}

int main(int argc, char** argv) {
    if (argc != 4) {
        fprintf(stderr, "Usage: basic image.rpgmvp image.png converted.rpgmvp\n");
        return 2;
    }
    size_t size;
    uint8_t* bytes = read_file(argv[1], &size);
    bool ok = bytes && convert(bytes, size, argv[2], argv[3]);
    free(bytes);
    if (!ok)
        fprintf(stderr, "Cannot convert PNG or create output files\n");
    return ok ? 0 : 1;
}
