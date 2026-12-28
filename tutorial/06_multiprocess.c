#include "common.h"
#include <sys/wait.h>
#include <unistd.h>

static int exchange(void *space, int writing) {
    char key[64], text[64];
    kv_value value;
    char type[32];
    for (int64_t number = 0; number < 500; ++number) {
        snprintf(key, sizeof key, "/mp/k%lld", (long long)number);
        if (writing) {
            if (kv_set_int(space, key, number)) return 1;
            if (number % 5 == 0) kv_del(space, key);
            continue;
        }
        int missing = kv_read(space, key, &value);
        if (number % 5 == 0) {
            if (!missing) return 1;
            continue;
        }
        if (missing || strcmp(kv_kind(&value, type, sizeof type), "int64") ||
            value.body_len != sizeof number || memcmp(value.body, &number, sizeof number)) return 1;
    }
    for (int number = 0; number < 100; ++number) {
        snprintf(key, sizeof key, "/mp/s%d", number);
        snprintf(text, sizeof text, "value_%d", number);
        if (writing) {
            if (kv_set_str(space, key, text)) return 1;
        } else if (kv_read(space, key, &value) || strcmp(kv_kind(&value, type, sizeof type), "[]char/utf8") ||
                   value.body_len != strlen(text) || memcmp(value.body, text, strlen(text))) return 1;
    }
    uint8_t block[1024];
    for (int number = 0; number < 20; ++number) {
        snprintf(key, sizeof key, "/mp/block%d", number);
        memset(block, number, sizeof block);
        if (writing) {
            if (kv_set_bytes(space, key, block, sizeof block, "[1024]uint8")) return 1;
        } else if (kv_read(space, key, &value) || strcmp(kv_kind(&value, type, sizeof type), "[1024]uint8") ||
                   value.body_len != sizeof block || memcmp(value.body, block, sizeof block)) return 1;
    }
    return 0;
}

int main(int count, char **arguments) {
    if (count != 2) return 2;
    pid_t writer = fork();
    if (writer < 0) return 1;
    if (writer == 0) {
        void *space = kv_open_shm(arguments[1]);
        if (!space) _exit(1);
        kv_mkindex(space, "/mp/");
        int result = exchange(space, 1);
        kvspaceClose(space);
        _exit(result);
    }
    int status;
    if (waitpid(writer, &status, 0) != writer || !WIFEXITED(status) || WEXITSTATUS(status)) return 1;
    void *space = kv_open_shm(arguments[1]);
    if (!space) return 1;
    int result = exchange(space, 0);
    kvspaceClose(space);
    if (!result) printf("writer %ld, reader %ld, 520 values and 100 deletions verified\n",
                        (long)writer, (long)getpid());
    return result;
}
