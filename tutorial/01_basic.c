#include "common.h"
#include <stdio.h>

static void get(void *kv, const char *key) {
    kv_value v;
    if (kv_read(kv, key, &v) != 0) { printf("%s\t(nil)\n", key); return; }
    char kind[32];
    kv_kind(&v, kind, sizeof kind);
    printf("%s\t%s:", key, kind);
    if (strcmp(kind, "int64") == 0 && v.body_len >= 8) printf("%" PRId64, kv_int64(&v));
    else if (strcmp(kind, "[]char/utf8") == 0) printf("%.*s", (int)v.body_len, v.body);
    printf("\n");
}

static void list(void *kv, const char *dir, int show_kind) {
    uint32_t len; uint8_t *out = NULL;
    kv_list(kv, dir, &out, &len);
    if (!out || len == 0) return;
    uint32_t i = 0;
    while (i < len) {
        uint32_t j = i;
        while (j < len && out[j] != '\n') j++;
        char name[256];
        uint32_t n = j - i;
        if (n >= sizeof(name)) n = sizeof(name) - 1;
        memcpy(name, out + i, n); name[n] = 0;
        if (show_kind) {
            char full[512]; snprintf(full, sizeof(full), "%s%s", dir, name);
            kv_value v;
            if (kv_read(kv, full, &v) == 0) {
                char kind[32];
                kv_kind(&v, kind, sizeof kind);
                printf("%s\t%s", name, kind);
                if (strcmp(kind, "int64") == 0 && v.body_len >= 8) printf("\t%" PRId64, kv_int64(&v));
                printf("\n");
            }
        } else {
            printf("%s\n", name);
        }
        i = j + 1;
    }
    free(out);
}

int main(int argument_count, char **arguments) {
    if (argument_count != 2) return 2;
    const char *path = arguments[1];
    void *kv = kv_open_shm(path);
    if (!kv) return 1;
    kv_mkindex(kv, "/t01/");

    printf("=== Set & Get ===\n");
    if (kv_set_int(kv, "/t01/a", 42)) return 1;
    get(kv, "/t01/a");

    printf("=== Set & List ===\n");
    if (kv_set_int(kv, "/t01/b", 7)) return 1;
    if (kv_set_str(kv, "/t01/c", "hello")) return 1;
    list(kv, "/t01/", 1);

    printf("=== Get bulk ===\n");
    get(kv, "/t01/a"); get(kv, "/t01/b"); get(kv, "/t01/c");

    printf("=== Get nil ===\n");
    get(kv, "/t01/nonexist");

    printf("=== Del ===\n");
    kv_del(kv, "/t01/a");
    get(kv, "/t01/a");
    list(kv, "/t01/", 0);

    kvspaceClose(kv);
    return 0;
}
