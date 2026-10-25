/* Own freestanding helper required by the generated signature comparisons.
   No libc dependency, global state, constructors, resource lookup or callbacks. */
#include <stddef.h>
#include "l400_service_resources_v1.h"
struct state_ref { void *data; uint32_t length; };
int memcmp(const void *left,const void *right,size_t n) {
 const unsigned char *a=left,*b=right;size_t i;
 for(i=0;i<n;++i){if(a[i]!=b[i])return a[i]<b[i]?-1:1;}
 return 0;
}
