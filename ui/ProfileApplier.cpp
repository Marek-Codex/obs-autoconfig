#include "ProfileApplier.hpp"
#include "HardwareProbe.hpp"
#include "SvgIcon.hpp"
#include "autoconfig_ffi.h"

#include <obs.h>
#include <obs-frontend-api.h>
#include <obs-module.h>
#include <util/config-file.h>
#include <util/platform.h>

#include <QDateTime>
#include <QFile>
#include <QJsonDocument>
#include <QSaveFile>

#include <atomic>

namespace ProfileApplier {

namespace {

constexpr const char *kBounceProfile = "__obs_autoconfig_reload__";
std::atomic<bool> g_applying{false};

struct ApplyingGuard {
    std::atomic<bool> &flag;
    explicit ApplyingGuard(std::atomic<bool> &f) : flag(f) {}
    ~ApplyingGuard() { flag.store(false); }
    ApplyingGuard(const ApplyingGuard &) = delete;
    ApplyingGuard &operator=(const ApplyingGuard &) = delete;
};

QString backup_dir_path()
{
    char *dir = obs_module_config_path("backups");
    QString p = dir ? QString::fromUtf8(dir) : QString();
    if (dir) {
        os_mkdirs(dir);
        bfree(dir);
    }
    return p;
}

bool write_text_atomic(const QString &path, const QString &text)
{
    QSaveFile f(path);
    if (!f.open(QIODevice::WriteOnly)) return false;
    const QByteArray bytes = text.toUtf8();
    return f.write(bytes) == bytes.size() && f.commit();
}

bool write_encoder_json_file(const QString &path, const QString &enc_id, const QJsonObject &desired)
{
    if (enc_id == "none" || desired.isEmpty()) {
        return write_text_atomic(path, "{}\n");
    }
    const QJsonObject clean = HardwareProbe::sanitize_encoder_json(enc_id, desired);
    const QByteArray json = QJsonDocument(clean).toJson(QJsonDocument::Indented);
    obs_data_t *d = obs_data_create_from_json(json.constData());
    if (!d) {
        return false;
    }
    const bool ok = obs_data_save_json_safe(d, path.toUtf8().constData(), "tmp", "bak");
    obs_data_release(d);
    return ok;
}

bool write_backup_object_to_dir(const QJsonObject &b, const QString &orig_dir)
{
    bool ok = write_text_atomic(orig_dir + "/basic.ini", b["basic_ini_raw"].toString());
    const QString se_path = orig_dir + "/streamEncoder.json";
    if (b["had_stream_encoder_json"].toBool()) {
        ok = write_text_atomic(se_path, b["stream_encoder_raw"].toString()) && ok;
    } else if (QFile::exists(se_path)) {
        ok = QFile::remove(se_path) && ok;
    }
    const QString re_path = orig_dir + "/recordEncoder.json";
    if (b["had_record_encoder_json"].toBool()) {
        ok = write_text_atomic(re_path, b["record_encoder_raw"].toString()) && ok;
    } else if (QFile::exists(re_path)) {
        ok = QFile::remove(re_path) && ok;
    }
    return ok;
}

bool rollback_saved_backup(const QString &orig_profile, const QString &orig_dir)
{
    const QJsonObject resp = SvgIcon::parse_json_obj(
        autoconfig_backup_load_json(backup_dir_path().toUtf8().constData(), orig_profile.toUtf8().constData()));
    if (!resp["ok"].toBool()) {
        return false;
    }
    return write_backup_object_to_dir(resp["backup"].toObject(), orig_dir);
}

QString format_rollback_message(const QString &failure_reason, bool restored)
{
    if (restored) {
        return failure_reason + " Original OBS profile was restored from backup.";
    }
    return failure_reason + " Automatic rollback also failed — manual recovery backup is saved in: " + backup_dir_path();
}

bool verify_json_object_file(const QString &path)
{
    bool exists = false;
    const QString raw = HardwareProbe::read_text_file(path, &exists);
    if (!exists) {
        return false;
    }
    QJsonParseError err{};
    const QJsonDocument doc = QJsonDocument::fromJson(raw.toUtf8(), &err);
    return err.error == QJsonParseError::NoError && doc.isObject();
}

bool verify_saved_profile(
    const QString &orig_dir,
    bool apply_stream,
    const QString &stream_enc,
    bool apply_rec,
    const QString &rec_enc)
{
    const QString ini_path = orig_dir + "/basic.ini";
    config_t *vcfg = nullptr;
    if (config_open(&vcfg, ini_path.toUtf8().constData(), CONFIG_OPEN_EXISTING) != CONFIG_SUCCESS || !vcfg) {
        return false;
    }
    bool ok = (QString::fromUtf8(config_get_string(vcfg, "Output", "Mode")) == "Advanced");
    if (ok && apply_stream) {
        ok = (QString::fromUtf8(config_get_string(vcfg, "AdvOut", "Encoder")) == stream_enc);
    }
    if (ok && apply_rec) {
        ok = (QString::fromUtf8(config_get_string(vcfg, "AdvOut", "RecEncoder")) == rec_enc);
    }
    config_close(vcfg);
    if (!ok) {
        return false;
    }
    if (apply_stream && !verify_json_object_file(orig_dir + "/streamEncoder.json")) {
        return false;
    }
    if (apply_rec && !verify_json_object_file(orig_dir + "/recordEncoder.json")) {
        return false;
    }
    return true;
}

void apply_fps_to_config(config_t *cfg, int fps)
{
    if (fps == 30 || fps == 60) {
        config_set_int(cfg, "Video", "FPSType", 0);
        config_set_string(cfg, "Video", "FPSCommon", fps == 30 ? "30" : "60");
        config_set_int(cfg, "Video", "FPSInt", fps);
    } else {
        config_set_int(cfg, "Video", "FPSType", 1);
        config_set_int(cfg, "Video", "FPSInt", fps);
    }
}

bool save_current_backup(const QString &profile_name, const QString &profile_dir, QString &out_error)
{
    bool has_ini = false, has_se = false, has_re = false;
    const QString ini_raw = HardwareProbe::read_text_file(profile_dir + "/basic.ini", &has_ini);
    if (!has_ini) {
        out_error = "Could not read basic.ini from the active OBS profile.";
        return false;
    }
    const QString se_raw = HardwareProbe::read_text_file(profile_dir + "/streamEncoder.json", &has_se);
    const QString re_raw = HardwareProbe::read_text_file(profile_dir + "/recordEncoder.json", &has_re);

    QJsonObject payload{
        {"schema_version", 1},
        {"profile_name", profile_name},
        {"created_unix_sec", static_cast<qint64>(QDateTime::currentSecsSinceEpoch())},
        {"basic_ini_raw", ini_raw},
        {"had_stream_encoder_json", has_se},
        {"stream_encoder_raw", se_raw},
        {"had_record_encoder_json", has_re},
        {"record_encoder_raw", re_raw},
    };
    const QString payload_str = QString::fromUtf8(QJsonDocument(payload).toJson(QJsonDocument::Compact));
    const QJsonObject res = SvgIcon::parse_json_obj(
        autoconfig_backup_save_json(backup_dir_path().toUtf8().constData(), payload_str.toUtf8().constData()));
    if (!res["ok"].toBool()) {
        out_error = res["error"].toString("Failed to save profile backup.");
        return false;
    }
    return true;
}

bool bounce_profile_exists()
{
    char **list = obs_frontend_get_profiles();
    if (!list) return false;
    bool found = false;
    for (char **p = list; *p; ++p) {
        if (QString::fromUtf8(*p) == kBounceProfile) {
            found = true;
            break;
        }
    }
    bfree(list);
    return found;
}

void begin_profile_bounce()
{
    if (bounce_profile_exists()) {
        obs_frontend_set_current_profile(kBounceProfile);
    } else {
        obs_frontend_create_profile(kBounceProfile);
    }
}

void finish_profile_bounce(const QString &orig_profile)
{
    obs_frontend_set_current_profile(orig_profile.toUtf8().constData());
    if (bounce_profile_exists()) {
        obs_frontend_delete_profile(kBounceProfile);
    }
    obs_frontend_save();
}

} // namespace

bool is_obs_output_busy()
{
    return obs_frontend_streaming_active() ||
           obs_frontend_recording_active() ||
           obs_frontend_replay_buffer_active() ||
           obs_frontend_virtualcam_active();
}

QJsonObject backup_status_for_current_profile()
{
    char *pname = obs_frontend_get_current_profile();
    const QString name = pname ? QString::fromUtf8(pname) : QString();
    bfree(pname);
    if (name.isEmpty()) return {};
    return SvgIcon::parse_json_obj(
        autoconfig_backup_status_json(backup_dir_path().toUtf8().constData(), name.toUtf8().constData()));
}

bool apply_plan(const QJsonObject &plan, QString &out_error)
{
    if (g_applying.exchange(true)) {
        out_error = "Another apply operation is already in progress.";
        return false;
    }
    ApplyingGuard guard(g_applying);
    if (is_obs_output_busy()) {
        out_error = "Stop streaming, recording, replay buffer, and virtual camera before applying.";
        return false;
    }

    char *pname = obs_frontend_get_current_profile();
    char *ppath = obs_frontend_get_current_profile_path();
    const QString orig_profile = pname ? QString::fromUtf8(pname) : QString();
    const QString orig_dir = ppath ? QString::fromUtf8(ppath) : QString();
    bfree(pname);
    bfree(ppath);

    if (orig_profile.isEmpty() || orig_dir.isEmpty()) {
        out_error = "Active OBS profile path could not be resolved.";
        return false;
    }

    if (!save_current_backup(orig_profile, orig_dir, out_error)) {
        return false;
    }

    // Bounce OBS onto a temporary profile so orig_profile is cleanly flushed & unloaded.
    begin_profile_bounce();

    const QString ini_path = orig_dir + "/basic.ini";
    config_t *cfg = nullptr;
    if (config_open(&cfg, ini_path.toUtf8().constData(), CONFIG_OPEN_EXISTING) != CONFIG_SUCCESS || !cfg) {
        finish_profile_bounce(orig_profile);
        out_error = "Could not open basic.ini for editing.";
        return false;
    }

    const QJsonObject video = plan["video"].toObject();
    const QJsonObject audio = plan["audio"].toObject();
    const bool apply_stream = plan["apply_stream"].toBool(true);
    const bool apply_rec = plan["apply_recording"].toBool(true);

    config_set_string(cfg, "Output", "Mode", "Advanced");

    const QString stream_enc = plan["stream_encoder_id"].toString("obs_x264");
    const QString rec_enc = plan["rec_encoder_id"].toString("none");

    if (apply_stream) {
        config_set_bool(cfg, "Stream1", "IgnoreRecommended", plan["ignore_recommended"].toBool(false));
        config_set_bool(cfg, "AdvOut", "ApplyServiceSettings", plan["apply_service_settings"].toBool(true));
        config_set_string(cfg, "AdvOut", "Encoder", stream_enc.toUtf8().constData());

        // Stream rescale preserves native recording canvas when stream is downscaled.
        const bool use_rescale = video["use_stream_rescale"].toBool(false);
        config_set_bool(cfg, "AdvOut", "UseRescale", use_rescale);
        if (use_rescale) {
            const QString res_str = QString("%1x%2").arg(video["stream_cx"].toInt()).arg(video["stream_cy"].toInt());
            config_set_string(cfg, "AdvOut", "RescaleRes", res_str.toUtf8().constData());
            config_set_int(cfg, "AdvOut", "RescaleFilter", video["stream_rescale_filter"].toInt(4));
        }

        // Stream audio & VOD track
        config_set_string(cfg, "AdvOut", "AudioEncoder", audio["stream_audio_encoder"].toString("ffmpeg_aac").toUtf8().constData());
        config_set_int(cfg, "AdvOut", "TrackIndex", audio["track_index"].toInt(1));
        config_set_bool(cfg, "AdvOut", "VodTrackEnabled", audio["vod_track_enabled"].toBool(false));
        config_set_int(cfg, "AdvOut", "VodTrackIndex", audio["vod_track_index"].toInt(2));
        const int ab = audio["track_bitrate_kbps"].toInt(160);
        for (int t = 1; t <= 6; ++t) {
            config_set_int(cfg, "AdvOut", QString("Track%1Bitrate").arg(t).toUtf8().constData(), ab);
        }
    } else {
        const char *existing_enc = config_get_string(cfg, "AdvOut", "Encoder");
        if (!existing_enc || !*existing_enc) {
            config_set_string(cfg, "AdvOut", "Encoder", "obs_x264");
        }
    }

    if (apply_rec) {
        config_set_string(cfg, "AdvOut", "RecType", "Standard");
        config_set_string(cfg, "AdvOut", "RecEncoder", rec_enc.toUtf8().constData());
        config_set_string(cfg, "AdvOut", "RecFormat2", plan["rec_format"].toString("mkv").toUtf8().constData());
        config_set_int(cfg, "AdvOut", "RecTracks", plan["rec_tracks_mask"].toInt(1));
        config_set_string(cfg, "AdvOut", "RecAudioEncoder", audio["rec_audio_encoder"].toString("ffmpeg_aac").toUtf8().constData());
    }

    // Video canvas & audio sample rate
    config_set_int(cfg, "Video", "OutputCX", video["output_cx"].toInt(1920));
    config_set_int(cfg, "Video", "OutputCY", video["output_cy"].toInt(1080));
    apply_fps_to_config(cfg, video["fps"].toInt(60));
    config_set_string(cfg, "Video", "ScaleType", video["scale_type"].toString("lanczos").toUtf8().constData());
    config_set_int(cfg, "Audio", "SampleRate", audio["sample_rate"].toInt(48000));

    const int save_rc = config_save_safe(cfg, "tmp", "bak");
    config_close(cfg);
    if (save_rc != CONFIG_SUCCESS) {
        const bool restored = rollback_saved_backup(orig_profile, orig_dir);
        finish_profile_bounce(orig_profile);
        out_error = format_rollback_message("Failed to save basic.ini.", restored);
        return false;
    }

    if (apply_stream && !write_encoder_json_file(orig_dir + "/streamEncoder.json", stream_enc, plan["stream_encoder_settings"].toObject())) {
        const bool restored = rollback_saved_backup(orig_profile, orig_dir);
        finish_profile_bounce(orig_profile);
        out_error = format_rollback_message("Failed to write streamEncoder.json.", restored);
        return false;
    }
    if (apply_rec && !write_encoder_json_file(orig_dir + "/recordEncoder.json", rec_enc, plan["rec_encoder_settings"].toObject())) {
        const bool restored = rollback_saved_backup(orig_profile, orig_dir);
        finish_profile_bounce(orig_profile);
        out_error = format_rollback_message("Failed to write recordEncoder.json.", restored);
        return false;
    }

    if (!verify_saved_profile(orig_dir, apply_stream, stream_enc, apply_rec, rec_enc)) {
        const bool restored = rollback_saved_backup(orig_profile, orig_dir);
        finish_profile_bounce(orig_profile);
        out_error = format_rollback_message("Saved profile configuration could not be verified.", restored);
        return false;
    }

    // Reload orig_profile cleanly into OBSBasic RAM (runs ResetVideo + ResetAudio + ResetOutputs!)
    finish_profile_bounce(orig_profile);
    return true;
}

bool restore_backup(QString &out_error)
{
    if (g_applying.exchange(true)) {
        out_error = "Another apply operation is already in progress.";
        return false;
    }
    ApplyingGuard guard(g_applying);
    if (is_obs_output_busy()) {
        out_error = "Stop streaming, recording, replay buffer, and virtual camera before restoring.";
        return false;
    }

    char *pname = obs_frontend_get_current_profile();
    char *ppath = obs_frontend_get_current_profile_path();
    const QString orig_profile = pname ? QString::fromUtf8(pname) : QString();
    const QString orig_dir = ppath ? QString::fromUtf8(ppath) : QString();
    bfree(pname);
    bfree(ppath);

    if (orig_profile.isEmpty() || orig_dir.isEmpty()) {
        out_error = "Active OBS profile path could not be resolved.";
        return false;
    }

    const QJsonObject resp = SvgIcon::parse_json_obj(
        autoconfig_backup_load_json(backup_dir_path().toUtf8().constData(), orig_profile.toUtf8().constData()));
    if (!resp["ok"].toBool()) {
        out_error = resp["error"].toString("No backup available for this profile.");
        return false;
    }
    const QJsonObject b = resp["backup"].toObject();

    // Capture current state in memory so a partial restore failure can roll back.
    bool cur_has_ini = false, cur_has_se = false, cur_has_re = false;
    const QString ini_cur = HardwareProbe::read_text_file(orig_dir + "/basic.ini", &cur_has_ini);
    const QString se_cur = HardwareProbe::read_text_file(orig_dir + "/streamEncoder.json", &cur_has_se);
    const QString re_cur = HardwareProbe::read_text_file(orig_dir + "/recordEncoder.json", &cur_has_re);
    const QJsonObject pre_restore{
        {"basic_ini_raw", ini_cur},
        {"had_stream_encoder_json", cur_has_se},
        {"stream_encoder_raw", se_cur},
        {"had_record_encoder_json", cur_has_re},
        {"record_encoder_raw", re_cur},
    };

    begin_profile_bounce();
    if (!write_backup_object_to_dir(b, orig_dir)) {
        const bool reverted = cur_has_ini && write_backup_object_to_dir(pre_restore, orig_dir);
        finish_profile_bounce(orig_profile);
        out_error = reverted
            ? "Failed to write restored profile files. Your previous profile files were kept intact."
            : "Failed to write restored profile files and revert failed — manual recovery backup is saved in: " + backup_dir_path();
        return false;
    }
    finish_profile_bounce(orig_profile);
    return true;
}

} // namespace ProfileApplier
