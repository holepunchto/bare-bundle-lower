#include <assert.h>
#include <bare.h>
#include <js.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

// Implemented in Rust, see `src/lib.rs`.

typedef struct {
  const uint8_t *data;
  size_t len;
} bare_bundle_lower_string_t;

typedef struct {
  bare_bundle_lower_string_t target;
  bare_bundle_lower_string_t format;
  bare_bundle_lower_string_t jsx_import_source;
} bare_bundle_lower_options_t;

typedef struct {
  bare_bundle_lower_string_t url;
  uint32_t start;
  uint32_t end;
  bare_bundle_lower_string_t message;
} bare_bundle_lower_diagnostic_t;

typedef struct {
  const uint8_t *data;
  size_t len;
  bare_bundle_lower_string_t meta;
  const bare_bundle_lower_diagnostic_t *diagnostics;
  size_t diagnostics_len;
  void *internal;
} bare_bundle_lower_result_t;

int
bare_bundle_lower(const bare_bundle_lower_options_t *options, const uint8_t *input, size_t len, bare_bundle_lower_result_t *result);

int
bare_bundle_lower_module(const bare_bundle_lower_options_t *options, const bare_bundle_lower_string_t *url, const bare_bundle_lower_string_t *kind, const uint8_t *input, size_t len, bare_bundle_lower_result_t *result);

void
bare_bundle_lower_result_free(bare_bundle_lower_result_t *result);

static int
bare_bundle_lower__get_int64(js_env_t *env, js_value_t *value, int64_t *result) {
  int err;

  bool is_number;
  err = js_is_number(env, value, &is_number);
  assert(err == 0);

  if (!is_number) return -1;

  err = js_get_value_int64(env, value, result);
  assert(err == 0);

  return 0;
}

static int
bare_bundle_lower__get_string(js_env_t *env, js_value_t *value, bare_bundle_lower_string_t *result) {
  int err;

  bool is_string;
  err = js_is_string(env, value, &is_string);
  assert(err == 0);

  if (!is_string) return -1;

  size_t len;
  err = js_get_value_string_utf8(env, value, NULL, 0, &len);
  assert(err == 0);

  utf8_t *data = malloc(len + 1);

  if (data == NULL) return -1;

  err = js_get_value_string_utf8(env, value, data, len + 1, NULL);
  assert(err == 0);

  result->data = data;
  result->len = len;

  return 0;
}

static js_value_t *
bare_bundle_lower__create_diagnostics(js_env_t *env, const bare_bundle_lower_result_t *result) {
  int err;

  js_value_t *diagnostics;
  err = js_create_array_with_length(env, result->diagnostics_len, &diagnostics);
  assert(err == 0);

  for (size_t i = 0; i < result->diagnostics_len; i++) {
    const bare_bundle_lower_diagnostic_t *diagnostic = &result->diagnostics[i];

    js_value_t *entry;
    err = js_create_object(env, &entry);
    assert(err == 0);

    err = js_set_element(env, diagnostics, (uint32_t) i, entry);
    if (err < 0) return NULL;

    js_value_t *val;

    err = js_create_string_utf8(env, diagnostic->url.data, diagnostic->url.len, &val);
    if (err < 0) return NULL;

    err = js_set_named_property(env, entry, "url", val);
    if (err < 0) return NULL;

    err = js_create_uint32(env, diagnostic->start, &val);
    assert(err == 0);

    err = js_set_named_property(env, entry, "start", val);
    if (err < 0) return NULL;

    err = js_create_uint32(env, diagnostic->end, &val);
    assert(err == 0);

    err = js_set_named_property(env, entry, "end", val);
    if (err < 0) return NULL;

    err = js_create_string_utf8(env, diagnostic->message.data, diagnostic->message.len, &val);
    if (err < 0) return NULL;

    err = js_set_named_property(env, entry, "message", val);
    if (err < 0) return NULL;
  }

  return diagnostics;
}

static void
bare_bundle_lower__on_finalize(js_env_t *env, void *data, void *finalize_hint) {
  bare_bundle_lower_result_t *result = finalize_hint;

  bare_bundle_lower_result_free(result);

  free(result);
}

// Reads the input from `argv[0]`, `argv[1]` and `argv[2]` as a buffer, an
// offset and a length. Throws and returns -1 if they are not valid.
static int
bare_bundle_lower__get_input(js_env_t *env, js_value_t **argv, const uint8_t **input, size_t *input_len, uint8_t **copy) {
  int err;

  bool is_arraybuffer;
  err = js_is_arraybuffer(env, argv[0], &is_arraybuffer);
  assert(err == 0);

  bool is_sharedarraybuffer;
  err = js_is_sharedarraybuffer(env, argv[0], &is_sharedarraybuffer);
  assert(err == 0);

  if (!is_arraybuffer && !is_sharedarraybuffer) {
    err = js_throw_type_error(env, NULL, "Input must be a buffer");
    assert(err == 0);

    return -1;
  }

  void *data;
  size_t byte_len;

  if (is_sharedarraybuffer) {
    err = js_get_sharedarraybuffer_info(env, argv[0], &data, &byte_len);
  } else {
    err = js_get_arraybuffer_info(env, argv[0], &data, &byte_len);
  }

  assert(err == 0);

  int64_t offset;
  if (bare_bundle_lower__get_int64(env, argv[1], &offset) < 0) {
    err = js_throw_type_error(env, NULL, "Offset must be a number");
    assert(err == 0);

    return -1;
  }

  int64_t len;
  if (bare_bundle_lower__get_int64(env, argv[2], &len) < 0) {
    err = js_throw_type_error(env, NULL, "Length must be a number");
    assert(err == 0);

    return -1;
  }

  if (offset < 0 || len < 0 || (uint64_t) offset + (uint64_t) len > byte_len) {
    err = js_throw_range_error(env, NULL, "Offset and length are out of bounds");
    assert(err == 0);

    return -1;
  }

  *input = (const uint8_t *) data + offset;
  *input_len = (size_t) len;
  *copy = NULL;

  // The lowering reads the input as UTF-8 text and must not see it change
  // while it works, which shared memory would allow. Lower a private copy.
  if (is_sharedarraybuffer && len > 0) {
    *copy = malloc((size_t) len);

    if (*copy == NULL) {
      err = js_throw_error(env, NULL, "Out of memory");
      assert(err == 0);

      return -1;
    }

    memcpy(*copy, *input, (size_t) len);

    *input = *copy;
  }

  return 0;
}

static void
bare_bundle_lower__free_options(bare_bundle_lower_options_t *options) {
  free((void *) options->target.data);
  free((void *) options->format.data);
  free((void *) options->jsx_import_source.data);
}

// Reads the options from `argv[0]`, `argv[1]` and `argv[2]` as the target, the
// format and the JSX import source. Throws and returns -1 if they are not
// valid.
static int
bare_bundle_lower__get_options(js_env_t *env, js_value_t **argv, bare_bundle_lower_options_t *options) {
  int err;

  *options = (bare_bundle_lower_options_t){0};

  if (bare_bundle_lower__get_string(env, argv[0], &options->target) < 0) {
    err = js_throw_type_error(env, NULL, "Target must be a string");
    assert(err == 0);

    return -1;
  }

  if (bare_bundle_lower__get_string(env, argv[1], &options->format) < 0) {
    bare_bundle_lower__free_options(options);

    err = js_throw_type_error(env, NULL, "Format must be a string");
    assert(err == 0);

    return -1;
  }

  if (bare_bundle_lower__get_string(env, argv[2], &options->jsx_import_source) < 0) {
    bare_bundle_lower__free_options(options);

    err = js_throw_type_error(env, NULL, "JSX import source must be a string");
    assert(err == 0);

    return -1;
  }

  return 0;
}

static js_value_t *
bare_bundle_lower__create_output(js_env_t *env, int status, bare_bundle_lower_result_t *result) {
  int err;

  js_value_t *output;
  err = js_create_object(env, &output);
  assert(err == 0);

  if (status == 0) {
    js_value_t *meta;
    err = js_create_string_utf8(env, result->meta.data, result->meta.len, &meta);

    if (err < 0) {
      bare_bundle_lower_result_free(result);

      return NULL;
    }

    err = js_set_named_property(env, output, "meta", meta);

    if (err < 0) {
      bare_bundle_lower_result_free(result);

      return NULL;
    }

    bare_bundle_lower_result_t *owned = malloc(sizeof(bare_bundle_lower_result_t));

    if (owned == NULL) {
      bare_bundle_lower_result_free(result);

      err = js_throw_error(env, NULL, "Out of memory");
      assert(err == 0);

      return NULL;
    }

    *owned = *result;

    js_value_t *arraybuffer;
    err = js_create_external_arraybuffer(env, (void *) owned->data, owned->len, bare_bundle_lower__on_finalize, owned, &arraybuffer);

    if (err < 0) {
      bare_bundle_lower__on_finalize(env, NULL, owned);

      return NULL;
    }

    err = js_set_named_property(env, output, "buffer", arraybuffer);
    if (err < 0) return NULL;
  } else {
    js_value_t *diagnostics = bare_bundle_lower__create_diagnostics(env, result);

    bare_bundle_lower_result_free(result);

    if (diagnostics == NULL) return NULL;

    err = js_set_named_property(env, output, "diagnostics", diagnostics);
    if (err < 0) return NULL;
  }

  return output;
}

static js_value_t *
bare_bundle_lower_lower(js_env_t *env, js_callback_info_t *info) {
  int err;

  size_t argc = 6;
  js_value_t *argv[6];

  err = js_get_callback_info(env, info, &argc, argv, NULL, NULL);
  assert(err == 0);

  const uint8_t *input;
  size_t len;
  uint8_t *copy;
  if (bare_bundle_lower__get_input(env, argv, &input, &len, &copy) < 0) return NULL;

  bare_bundle_lower_options_t options;
  if (bare_bundle_lower__get_options(env, &argv[3], &options) < 0) {
    free(copy);

    return NULL;
  }

  bare_bundle_lower_result_t result;
  int status = bare_bundle_lower(&options, input, len, &result);

  free(copy);

  bare_bundle_lower__free_options(&options);

  return bare_bundle_lower__create_output(env, status, &result);
}

static js_value_t *
bare_bundle_lower_lower_module(js_env_t *env, js_callback_info_t *info) {
  int err;

  size_t argc = 8;
  js_value_t *argv[8];

  err = js_get_callback_info(env, info, &argc, argv, NULL, NULL);
  assert(err == 0);

  bare_bundle_lower_string_t url;
  if (bare_bundle_lower__get_string(env, argv[6], &url) < 0) {
    err = js_throw_type_error(env, NULL, "URL must be a string");
    assert(err == 0);

    return NULL;
  }

  bare_bundle_lower_string_t kind;
  if (bare_bundle_lower__get_string(env, argv[7], &kind) < 0) {
    free((void *) url.data);

    err = js_throw_type_error(env, NULL, "Type must be a string");
    assert(err == 0);

    return NULL;
  }

  const uint8_t *input;
  size_t len;
  uint8_t *copy;
  if (bare_bundle_lower__get_input(env, argv, &input, &len, &copy) < 0) {
    free((void *) url.data);
    free((void *) kind.data);

    return NULL;
  }

  bare_bundle_lower_options_t options;
  if (bare_bundle_lower__get_options(env, &argv[3], &options) < 0) {
    free(copy);
    free((void *) url.data);
    free((void *) kind.data);

    return NULL;
  }

  bare_bundle_lower_result_t result;
  int status = bare_bundle_lower_module(&options, &url, &kind, input, len, &result);

  free(copy);
  free((void *) url.data);
  free((void *) kind.data);

  bare_bundle_lower__free_options(&options);

  return bare_bundle_lower__create_output(env, status, &result);
}

static js_value_t *
bare_bundle_lower_exports(js_env_t *env, js_value_t *exports) {
  int err;

#define V(name, fn) \
  { \
    js_value_t *val; \
    err = js_create_function(env, name, -1, fn, NULL, &val); \
    assert(err == 0); \
    err = js_set_named_property(env, exports, name, val); \
    assert(err == 0); \
  }

  V("lower", bare_bundle_lower_lower)
  V("lowerModule", bare_bundle_lower_lower_module)
#undef V

  return exports;
}

BARE_MODULE(bare_bundle_lower, bare_bundle_lower_exports)
