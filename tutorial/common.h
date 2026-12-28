#ifndef KVSPACE_TUTORIAL_COMMON_H
#define KVSPACE_TUTORIAL_COMMON_H

#include <kvspace/kvspace.h>
#include <kvspace/kvspace_xvalue.h>
#include <kvlangxvalue/kvlangxvalue.h>
#include <stdint.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    const uint8_t *head;
    uint32_t head_len;
    const uint8_t *body;
    uint32_t body_len;
} kv_value;

static inline void *kv_open_shm(const char *path) {
    char dsn[512];
    snprintf(dsn, sizeof dsn, "shm://%s", path);
    return kvspaceConnect(dsn);
}

static inline uint8_t *kv_base(void *h) { return kvspaceXvalueInProcessAddress(h); }

static inline int kv_read(void *h, const char *key, kv_value *out) {
    uint64_t offset = 0;
    if (kvspaceResolveOffset(h, key, strlen(key), NULL, KVSPACE_TEXT_LITERAL, &offset) != KVSPACE_OK)
        return -1;
    uint8_t *base = kv_base(h);
    if (!base)
        return -1;
    const uint8_t *wire = base + offset;
    const kvspaceXvalueHead *head = (const kvspaceXvalueHead *)(const void *)wire;
    const uint64_t total = kvspaceXvalueHeadTotalLen(head);
    if (total == 0)
        return -1;
    out->head = wire;
    out->head_len = KVSPACE_XVALUE_HEAD_LEN;
    out->body = wire + KVSPACE_XVALUE_HEAD_LEN;
    out->body_len = (uint32_t)kvspaceXvalueHeadLen(head);
    return 0;
}

static inline const char *kv_kind(const kv_value *v, char *kind, size_t cap) {
    if (cap)
        kind[0] = 0;
    const kvspaceXvalueHead *head = (const kvspaceXvalueHead *)(const void *)v->head;
    const uint64_t total = kvspaceXvalueHeadTotalLen(head);
    if (total == 0 || cap == 0)
        return kind;
    const uint8_t *lt = NULL;
    uint16_t n = kvlangXvalueAttrLangtypeBounded(v->head, total, &lt);
    if (n >= cap)
        n = (uint16_t)(cap - 1);
    if (n)
        memcpy(kind, lt, n);
    kind[n] = 0;
    return kind;
}

static inline int64_t kv_int64(const kv_value *value) {
    int64_t number;
    memcpy(&number, value->body, sizeof number);
    return number;
}

static inline int kv_set_int(void *space, const char *key, int64_t value) {
    return !kvlangXvalueNewInt64(space, key, value, "int64");
}

static inline int kv_set_str(void *space, const char *key, const char *text) {
    return !kvlangXvalueNewChar(space, key, (const uint8_t *)text, strlen(text), "[]char/utf8");
}

static inline int kv_set_bytes(void *space, const char *key, const uint8_t *bytes,
                               uint32_t length, const char *langtype) {
    return !kvlangXvalueNewT(space, key, bytes, length, langtype);
}

static inline void kv_del(void *h, const char *key) {
    (void)kvspaceFree(h, key, strlen(key), NULL, KVSPACE_TEXT_LITERAL);
}

static inline void kv_mkindex(void *h, const char *prefix) {
    (void)kvspaceMakeIndex(h, prefix, strlen(prefix), NULL, KVSPACE_TEXT_LITERAL);
}

static inline int kv_list(void *h, const char *prefix, uint8_t **out, uint32_t *out_len) {
    *out = NULL;
    *out_len = 0;
    int64_t count = 0;
    uint64_t max_name = 0;
    if (kvspaceListLength(h, prefix, strlen(prefix), NULL, KVSPACE_TEXT_LITERAL, &count, &max_name) != KVSPACE_OK)
        return -1;
    if (count <= 0)
        return 0;
    char *names = malloc((size_t)count * (max_name + 1));
    uint64_t length = 0, listed = 0;
    uint64_t generation = 0;
    if (kvspaceList(h, prefix, strlen(prefix), NULL, KVSPACE_TEXT_LITERAL, names, (size_t)count * (max_name + 1),
                    &length, &listed, &generation) != KVSPACE_OK) {
        free(names);
        return -1;
    }

    uint8_t *buf = malloc(length);
    uint32_t used = 0;
    for (uint64_t i = 0; i < length; i++) {
        if (names[i] == '\0') {
            if (used > 0)
                buf[used++] = '\n';
        } else {
            buf[used++] = (uint8_t)names[i];
        }
    }
    free(names);
    *out = buf;
    *out_len = used && buf[used - 1] == '\n' ? used - 1 : used;
    return 0;
}

#endif
