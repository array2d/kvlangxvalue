extern "C" {
    #include <kvspace/kvspace.h>
    #include <kvspace/kvspace_xvalue.h>
    #include <kvlangxvalue/kvlangxvalue.h>
}

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <stdexcept>
#include <string>
#include <vector>
#include <unistd.h>

struct KV {
    void *kv;
    std::string path;

    KV(const char *p) : path(p) {
        std::string dsn = "shm://" + path;
        kv = kvspaceConnect(dsn.c_str());
        if (!kv) throw std::runtime_error("connect failed");
    }
    ~KV() { kvspaceClose(kv); }

    void set(const char *key, const char *type, const void *body, uint32_t length) {
        if (!kvlangXvalueNewT(kv, key, static_cast<const uint8_t *>(body), length, type))
            throw std::runtime_error(key);
    }

    bool get(const char *key, std::string &kind, std::string &raw) {
        uint64_t offset = 0;
        if (kvspaceResolveOffset(kv, key, strlen(key), nullptr, KVSPACE_TEXT_LITERAL, &offset) != KVSPACE_OK)
            return false;
        const uint8_t *base = kvspaceXvalueInProcessAddress(kv);
        if (!base) return false;
        const uint8_t *wire = base + offset;
        const auto *h = reinterpret_cast<const kvspaceXvalueHead *>(wire);
        const uint64_t total = kvspaceXvalueHeadTotalLen(h);
        if (total == 0) return false;
        const uint8_t *lt = nullptr;

        const uint16_t lt_len = kvlangXvalueAttrLangtypeBounded(wire, total, &lt);
        if (lt_len == 0 || lt == nullptr) return false;
        kind.assign(reinterpret_cast<const char *>(lt), lt_len);
        raw.assign(reinterpret_cast<const char *>(wire + KVSPACE_XVALUE_HEAD_LEN),
                   static_cast<size_t>(kvspaceXvalueHeadLen(h)));
        return true;
    }
    void del(const char *key) { kvspaceFree(kv, key, strlen(key), nullptr, KVSPACE_TEXT_LITERAL); }
    void deltree(const char *p) { kvspaceDeleteTree(kv, p, strlen(p), NULL, KVSPACE_TEXT_LITERAL); }
    void mkindex(const char *p) { kvspaceMakeIndex(kv, p, strlen(p), NULL, KVSPACE_TEXT_LITERAL); }

    std::vector<std::string> list(const char *prefix) {
        std::vector<std::string> r;
        int64_t count = 0; uint64_t max_name = 0;
        if (kvspaceListLength(kv, prefix, strlen(prefix), NULL, KVSPACE_TEXT_LITERAL, &count, &max_name) != KVSPACE_OK ||
            count <= 0)
            return r;
        std::vector<char> names(static_cast<size_t>(count) * (max_name + 1));
        uint64_t length = 0, listed = 0; uint64_t generation = 0;
        if (kvspaceList(kv, prefix, strlen(prefix), NULL, KVSPACE_TEXT_LITERAL, names.data(), names.size(),
                        &length, &listed, &generation) != KVSPACE_OK)
            return r;
        for (uint64_t i = 0; i < length;) {
            const char *name = names.data() + i;
            const size_t n = strlen(name);
            if (n) r.emplace_back(name, n);
            i += n + 1;
        }
        return r;
    }
};

int main(int count, char **arguments) {
    if (count != 2) return 2;
    KV kv(arguments[1]);
    kv.mkindex("/cpp/");
    int64_t number = 42;
    kv.set("/cpp/a", "int64", &number, sizeof number);
    kv.set("/cpp/b", "[]char/utf8", "hello", 5);

    std::string kind, raw;
    if (!kv.get("/cpp/a", kind, raw) || kind != "int64" || raw.size() != sizeof number ||
        memcmp(raw.data(), &number, sizeof number)) return 1;
    if (!kv.get("/cpp/b", kind, raw) || kind != "[]char/utf8" || raw != "hello") return 1;

    auto ns = kv.list("/cpp/");
    printf("list /cpp/:");
    for (auto &n : ns) printf(" %s", n.c_str());
    printf(" (count=%zu)\n", ns.size());

    kv.deltree("/cpp/");
    if (ns.size() != 2 || kv.get("/cpp/a", kind, raw)) return 1;
    printf("PASS cpp\n");
    return 0;
}
