// C interface of the OxiBoot Rust core (src/ffi.rs). Every returned `char *` must be released
// with oxi_free_string. Results are JSON; jobs report through an event callback.
#ifndef OXIBOOT_H
#define OXIBOOT_H

#include <stdint.h>

typedef struct OxiJob OxiJob;
typedef void (*OxiEventCb)(const char *event_json, void *user);

void oxi_free_string(char *s);
char *oxi_version(void);

char *oxi_list_devices(int32_t include_all);
char *oxi_inspect_image(const char *path);
char *oxi_hash_file(const char *path);

char *oxi_detect_language(void);
char *oxi_languages(void);
char *oxi_strings(const char *code);
char *oxi_saved_language(void);
void oxi_save_language(const char *code);

OxiJob *oxi_job_write_image(const char *device, const char *image, int32_t verify, int32_t eject,
                            OxiEventCb cb, void *user);
OxiJob *oxi_job_format(const char *device, int32_t scheme, int32_t fs, const char *label,
                       int32_t quick, OxiEventCb cb, void *user);
OxiJob *oxi_job_bad_blocks(const char *device, int32_t passes, OxiEventCb cb, void *user);
void oxi_job_cancel(OxiJob *h);
void oxi_job_free(OxiJob *h);

int32_t oxi_run_worker_files(const char *job, const char *events, const char *cancel);
int32_t oxi_run_worker_stdio(void);

#endif
