/* The C API the Rust side calls. */
#ifndef PUB_OPENER_PUBWRAP_H
#define PUB_OPENER_PUBWRAP_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct PubDoc PubDoc;

enum
{
  PUB_OK = 0,
  PUB_ERR_NOT_PUBLISHER = 1,
  PUB_ERR_FAILED = 2
};

/* Parses a publication held in memory. On success *out holds the result. */
int pub_open(const uint8_t *data, size_t len, PubDoc **out);
/* The drawing calls libmspub made, as a UTF-8 JSON array of
 * {"e": name, "p": {property: value or [ {...} ]}, "t": text} objects.
 * Not NUL-terminated; lives until pub_close. */
const char *pub_events(const PubDoc *doc, size_t *len);
void pub_close(PubDoc *doc);

#ifdef __cplusplus
}
#endif

#endif
