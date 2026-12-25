#ifndef L400_RUNTIME_H
#define L400_RUNTIME_H
#include <stddef.h>
#include <stdbool.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
/* Exact current-thread CPF match; CPF0000 catches any failing CPF in the
 * current subset. Malformed/non-CPF IDs never match. Does not clear status. */
bool l400_status_matches_cpf(const char *filter);
/* A process owns one persistent job connection. No automatic reconnection or
 * replay occurs after transport failure. Configure L400_RUNTIME_SOCKET before
 * the first call. Return value is the numeric CPF code (zero on success). */
unsigned int l400_command_keywords(const char *command, size_t count,
                                  const char *const *keywords,
                                  const char *const *values);
/* Same keyword/session contract, without printing result or diagnostics. */
unsigned int l400_command_keywords_silent(const char *command, size_t count,
                                  const char *const *keywords,
                                  const char *const *values);
/* Length-delimited UTF-8 command, including optional trailing space padding.
 * Stores structured results without printing; shares the keyword API's job.
 * The result belongs to the calling thread until its next command. */
uint32_t l400_command_buffer(const unsigned char *source, uint32_t length);
/* Last successful response's authenticated UID:PROFILE, with result_field
 * padding and status codes. Absent after an error or without a job identity. */
uint32_t l400_result_actor(unsigned char *buffer, uint32_t capacity, uint32_t *length);
/* Zero-based table/row/column indices. Values remain text (exact decimals).
 * Return: 0=value, 1=SQL NULL, 2=absent, 3=buffer too small, 4=invalid buffer.
 * On success: UTF-8 bytes then spaces, no NUL. length excludes padding.
 * On status 3: length gives required bytes; the buffer is unchanged.
 * NULL/absent leave the buffer unchanged and set length=0.
 * A zero capacity permits a NULL buffer. Output regions must not overlap.
 * These functions preserve the command CPF code and never reexecute it. */
uint32_t l400_result_field(uint32_t table, uint32_t row, uint32_t column,
                           unsigned char *buffer, uint32_t capacity,
                           uint32_t *length);
/* Explicit hexadecimal field decoder (for example DATA_HEX / KEYHEX).
 * Copies raw bytes including NUL, without padding or a terminator; trailing
 * destination bytes are unchanged. length counts decoded bytes. Status 5 means
 * malformed hex (no prefixes/whitespace/odd digits); 0..4 match result_field.
 * Invalid encoding, NULL/absent and small buffers leave the destination intact.
 * No partial copy, CPF change, command execution, receive or automatic retry.
 * Pointer/overlap rules match result_field. Empty hex is a valid empty value. */
uint32_t l400_result_hex_field(uint32_t table, uint32_t row, uint32_t column,
                              unsigned char *buffer, uint32_t capacity,
                              uint32_t *length);
uint32_t l400_result_message(unsigned char *buffer, uint32_t capacity,
                             uint32_t *length);
/* C-string variant: NUL terminator, no padding. Same statuses and CPF preservation;
 * length excludes NUL, so allocate length+1. No partial values on small buffers. */
uint32_t l400_result_cstring(uint32_t table, uint32_t row, uint32_t column,
                            unsigned char *buffer, uint32_t capacity,
                            uint32_t *length);
bool l400_runtime_configured(void);
/* With a configured runtime these wrappers use durable JOB(number), never PID.
 * Results use the same persistent connection, CPF and structured result ABI.
 * ENDJOB requires CONFIRM(*YES); it acknowledges intent, not observed exit.
 * Without runtime configuration the historical local registry remains separate. */
void l400_wrkactjob(void);
void l400_wrkactjob_spec(const char *spec);
void l400_wrkjob(const char *spec);
void l400_hldjob(const char *spec);
void l400_rlsjob(const char *spec);
void l400_endjob(const char *spec);

/* CALL character arguments are passed as UTF-8 argv values, not by-reference
 * IBM parameter storage. Preserves the caller job when invoked by the service. */
uint32_t l400_call_program(const char *program, uint32_t count,
                          const char *const *arguments);
unsigned int l400_last_cpf_code(void);
void l400_clear_status(void);
/* clc --module --entry L400CL_NAME: native static text ABI, version 1.
 * count is the number of supplied PGM PARM values, with no argv[0]. Missing
 * parameters retain CL defaults. Zero count permits NULL. The caller provides
 * valid arrays and NUL-terminated UTF-8 strings for the duration of the call.
 * Each value is bounded by MAX_ARGUMENT_BYTES, total INCLUDING NULs by
 * MAX_TOTAL_BYTES; count cannot exceed the module's declared parameter count.
 * Entry clears the current thread's old CPF; returns the numeric CPF (0=OK)
 * without reporting an outer CALL return. Capture/clear/propagate deliberately.
 * Locals are fresh each call; runtime job/transaction context is shared.
 * This is neither by-reference storage nor a new activation/call frame. */
#define L400_CL_MODULE_ABI "l400-cl-text-v1"
#define L400_CL_MODULE_MAX_PARAMETERS 64u
#define L400_CL_MODULE_MAX_ARGUMENT_BYTES 4096u
#define L400_CL_MODULE_MAX_TOTAL_BYTES 65536u
typedef uint32_t (*l400_cl_module_entry_v1)(uint32_t count,
                                          const char *const *arguments);
/* Generated CL exit: returns 0 on success, 1 on failure; reports uncaught CPF
 * once through an inherited private CALL channel, with no reconnect/retry. */
unsigned int l400_finish_program(void);
#ifdef __cplusplus
}
#endif
#endif
