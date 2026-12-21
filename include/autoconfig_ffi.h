#pragma once

#ifdef __cplusplus
extern "C" {
#endif

void autoconfig_free_string(char *ptr);
char *autoconfig_get_ui_icon_ops_json(const char *name_utf8);
char *autoconfig_analyze_upload_json(const char *samples_json_utf8);
char *autoconfig_recommend_json(const char *request_json_utf8);
char *autoconfig_backup_save_json(const char *backup_dir_utf8, const char *payload_json_utf8);
char *autoconfig_backup_status_json(const char *backup_dir_utf8, const char *profile_name_utf8);
char *autoconfig_backup_load_json(const char *backup_dir_utf8, const char *profile_name_utf8);

#ifdef __cplusplus
}
#endif
