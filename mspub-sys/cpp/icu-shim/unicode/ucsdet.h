/* Charset detection: the ucsdet calls libmspub makes. See utypes.h. */
#ifndef PUB_OPENER_ICU_SHIM_UCSDET_H
#define PUB_OPENER_ICU_SHIM_UCSDET_H

#include "utypes.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct UCharsetDetector UCharsetDetector;
typedef struct UCharsetMatch UCharsetMatch;

UCharsetDetector *ucsdet_open(UErrorCode *status);
void ucsdet_close(UCharsetDetector *ucsd);
void ucsdet_setText(UCharsetDetector *ucsd, const char *textIn, int32_t len, UErrorCode *status);
const UCharsetMatch **ucsdet_detectAll(UCharsetDetector *ucsd, int32_t *matchesFound, UErrorCode *status);
const char *ucsdet_getName(const UCharsetMatch *ucsm, UErrorCode *status);

#ifdef __cplusplus
}
#endif

#endif
