#include <stdint.h>
#include <string.h>
#include <stdlib.h>

// TypedValue for context updates
typedef enum {
    VALUE_NULL = 0,
    VALUE_STR = 1,
    VALUE_RAW = 2,
    VALUE_I64 = 3,
    VALUE_F64 = 4
} ValueType;

typedef struct {
    ValueType type;
    union {
        const char* str;
        struct { const void* ptr; size_t len; } raw;
        int64_t i64;
        double f64;
    };
} TypedValue;

// Plugin info
const char* plugin_name() { return "sample"; }
const char* plugin_version() { return "0.1.0"; }

// Lifecycle
int load() { return 0; }
int unload() { return 0; }
int init(const char* config_json) { return 0; }

// Get hook function pointer
void* get_hook(const char* hook_name) {
    if (strcmp(hook_name, "request_filter") == 0) {
        return request_filter;
    }
    if (strcmp(hook_name, "response_body_filter") == 0) {
        return response_body_filter;
    }
    if (strcmp(hook_name, "logging") == 0) {
        return logging;
    }
    return NULL;
}

// Hook implementations
int request_filter(void* ctx, void* session, int* handled) {
    // Just pass through
    return 0;
}

int response_body_filter(void* ctx, void* session, char** body_ptr, size_t* body_len, int end_of_stream) {
    // Pass through, could transform here
    return 0;
}

int logging(void* ctx, void* session, int error_code, const char* error_msg) {
    // Log and pass through
    return 0;
}
