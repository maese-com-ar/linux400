/* Own local ABI2 BY REFERENCE bridge, not symbols adopted from the host process. */
#include <stddef.h>
static const l400_service_cobol_borrowed_host_v1 *checked_host(const l400_service_cobol_borrowed_host_v1 *const *field) {
    if(!field || (uintptr_t)field%_Alignof(void *))return NULL;
    const l400_service_cobol_borrowed_host_v1 *h=*field;
    if(!h || (uintptr_t)h%_Alignof(l400_service_cobol_borrowed_host_v1) || h->abi_version!=2u || !h->work || !h->call)return NULL;
    return h;
}
uint32_t l400_service_cobol_borrowed_work_v1(const l400_service_cobol_borrowed_host_v1 *const *field,const uint64_t *units) {
    const l400_service_cobol_borrowed_host_v1 *h=checked_host(field);
    if(!h||!units||(uintptr_t)units%_Alignof(uint64_t))return L400_SERVICE_ARGUMENT;
    return h->work(h->context,*units);
}
uint32_t l400_service_cobol_borrowed_call_v1(const l400_service_cobol_borrowed_host_v1 *const *field,const uint8_t *alias,const uint32_t *alias_length,uint8_t *record,const uint32_t *length) {
    const l400_service_cobol_borrowed_host_v1 *h=checked_host(field);
    if(!h||!alias_length||!length||(uintptr_t)alias_length%_Alignof(uint32_t)||(uintptr_t)length%_Alignof(uint32_t)||!alias||!record||!*alias_length||*alias_length>32u||!*length||*length>65536u)return L400_SERVICE_ARGUMENT;
    return h->call(h->context,alias,*alias_length,record,*length);
}
