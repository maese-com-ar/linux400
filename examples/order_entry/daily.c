/* DAYBRG. The installer replaces the marker with the audited DDS bindings. */
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <stdlib.h>

/* ORDAPP generated PRTF binding */

extern uint32_t l400_command_buffer(const unsigned char *, uint32_t);
extern uint32_t l400_result_cstring(uint32_t,uint32_t,uint32_t,unsigned char*,uint32_t,uint32_t*);
extern unsigned int l400_last_cpf_code(void), l400_finish_program(void);
extern void l400_set_status_cpf(const char *);

enum { MAX_ORDERS = 128 };
struct closed_order {
    char oid[11], cid[11], rev[11], lines[3], net[20];
};
static struct closed_order selected[MAX_ORDERS];
static int32_t count, delivered;
static char key[40], sql_total[25];
static bool attempted;

int day_fail(void) {
    if (!l400_last_cpf_code()) l400_set_status_cpf("CPF0001");
    return 1;
}
int day_finish(void) {
    return (int)l400_finish_program();
}
static bool token(const char *s, int32_t len) {
    if (len < 1 || len > 10) return false;
    for (int32_t i=0; i<len; ++i)
        if (!(('A'<=s[i] && s[i]<='Z') || ('0'<=s[i] && s[i]<='9') || s[i]=='_'))
            return false;
    return true;
}
static bool read_field(int32_t row, int32_t col, char *dest, uint32_t capacity) {
    uint32_t n=0;
    return !l400_result_cstring(0,row,col,(unsigned char *)dest,capacity,&n)
        && n>0 && n<capacity && strlen(dest)==n;
}
#define READ(row,col,value) read_field((row),(col),(value),sizeof(value))

/* One statement snapshot. Reject any mismatch rather than silently dropping a
 * header with missing lines or a missing close record from a partial report. */
static const char query[] =
"RUNSQL SQL('SELECT trim(h.oid),trim(h.cid),h.rev,h.lines,h.net,"
"count(*) over (),cast(sum(h.net) over () as numeric(22,2)),"
"CASE WHEN e.action=''CLOSE'' AND e.rev=h.rev AND e.base=h.rev-1 AND e.net=h.net "
"AND e.cid=h.cid AND e.lines=h.lines AND d.n=h.lines AND d.net=h.net AND d.valid "
"AND h.net>=0 AND h.lines BETWEEN 1 AND 8 THEN 1 ELSE 0 END "
"FROM ordapp.ordhdr h LEFT JOIN ordapp.ordend e ON e.oid=h.oid "
"LEFT JOIN (SELECT oid,count(*) n,sum(amount) net,"
"bool_and(coalesce(qty>0 AND price>=0 AND amount=qty*price,false)) valid "
"FROM ordapp.ordline GROUP BY oid) d "
"ON d.oid=h.oid WHERE h.state=''CLOSED'' ORDER BY h.oid LIMIT 129')";

int day_load(const char *input, int32_t length, int32_t *rows) {
    if (!input || !rows || length!=4096 || count || attempted || !getenv("L400_RUNTIME_FD"))
        return day_fail();
    while (length && input[length-1]==' ') --length;
    if (!token(input,length)) return day_fail();
    snprintf(key,sizeof key,"ORDAPP-CLOSED-%.*s",length,input);
    if (l400_command_buffer((const unsigned char *)query,sizeof query-1)) return day_fail();
    char number[12];
    if (!READ(0,5,number) || strspn(number,"0123456789")!=strlen(number)
        || !READ(0,6,sql_total)) return day_fail();
    long n=strtol(number,NULL,10);
    if (n<1 || n>MAX_ORDERS) return day_fail();
    for (int32_t i=0;i<n;++i) {
        struct closed_order *r=&selected[i];
        char valid[2];
        if (!READ(i,0,r->oid) || !READ(i,1,r->cid) || !READ(i,2,r->rev)
            || !READ(i,3,r->lines) || !READ(i,4,r->net) || !READ(i,7,valid)
            || strcmp(valid,"1") || !token(r->oid,(int32_t)strlen(r->oid))
            || !token(r->cid,(int32_t)strlen(r->cid))) return day_fail();
    }
    *rows=count=(int32_t)n;
    return 0;
}
/* GnuCOBOL adds canonical 18-digit unsigned cents using packed decimal. */
int day_amount(int32_t index, char *amount, int32_t length) {
    if (index!=delivered+1 || index>count || !amount || length!=18) return day_fail();
    const char *value=selected[delivered].net;
    size_t n=strlen(value);
    if (n<4 || n>19 || value[n-3]!='.' || strspn(value,"0123456789")!=n-3
        || strspn(value+n-2,"0123456789")!=2) return day_fail();
    memset(amount,'0',18);
    memcpy(amount+19-n,value,n-3);
    memcpy(amount+16,value+n-2,2);
    ++delivered;
    return 0;
}
static int32_t day_produce(const l400_prtf_context_v1 *const *context) {
    uint32_t header=1, detail=2, n=sizeof day_header;
    if (l400_prtf_record_v1(context,&header,day_header,&n)) return 1;
    for (int32_t i=0;i<count;++i) {
        const struct closed_order *r=&selected[i];
        day_record_v1 record;
        n=sizeof record.bytes;
#define PUT(field,member) day_set_##field(&record,(const uint8_t *)r->member,(uint32_t)strlen(r->member))
        if (day_init(&record) || PUT(OID,oid) || PUT(CID,cid) || PUT(REV,rev)
            || PUT(NLINE,lines) || PUT(NET,net)
            || l400_prtf_record_v1(context,&detail,record.bytes,&n)) return 1;
#undef PUT
    }
    return 0;
}
int day_print(const char *total, int32_t bytes) {
    if (!total || bytes!=23 || attempted || count<1 || delivered!=count) return day_fail();
    attempted=true;
    while (bytes && *total==' ') { ++total; --bytes; }
    if ((size_t)bytes!=strlen(sql_total) || memcmp(total,sql_total,(size_t)bytes)) return day_fail();
    if (l400_prtf_program_run_v1(day_config,sizeof day_config,(const uint8_t *)key,
                                 strlen(key),day_produce)) return day_fail();
    return 0;
}
