#ifndef L400_SERVICE_IMAGE_V1_H
#define L400_SERVICE_IMAGE_V1_H
#include <stdint.h>
/* Optional local C image callbacks. No IBM ABI, pointer retention or unwind.
   The host supplies one zeroed, private aligned buffer with reviewed size.
   init returns0 only after successful construction; dispose returns0 only when
   the buffer needs no further native cleanup. A nonzero status may have effects
   and quarantines the image/buffer without replay or promised rollback.
   Callbacks perform no authentication. All residency/calls are host managed. */
uint32_t l400_service_state_init_v1(void *state, uint32_t length);
uint32_t l400_service_state_dispose_v1(void *state, uint32_t length);
#endif
