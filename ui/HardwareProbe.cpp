#include "HardwareProbe.hpp"

#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <dxgi.h>

#include <obs.h>
#include <obs-frontend-api.h>
#include <obs-module.h>
#include <util/config-file.h>

#include <QFile>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QScreen>
#include <QSettings>

#include <algorithm>
#include <cmath>
#include <cstring>
#include <vector>

namespace HardwareProbe {

namespace {

int query_physical_cores()
{
    DWORD len = 0;
    GetLogicalProcessorInformation(nullptr, &len);
    if (len == 0) return static_cast<int>(GetActiveProcessorCount(ALL_PROCESSOR_GROUPS));
    std::vector<BYTE> buf(len);
    auto *info = reinterpret_cast<SYSTEM_LOGICAL_PROCESSOR_INFORMATION *>(buf.data());
    if (!GetLogicalProcessorInformation(info, &len)) {
        return static_cast<int>(GetActiveProcessorCount(ALL_PROCESSOR_GROUPS));
    }
    int cores = 0;
    const DWORD count = len / sizeof(SYSTEM_LOGICAL_PROCESSOR_INFORMATION);
    for (DWORD i = 0; i < count; ++i) {
        if (info[i].Relationship == RelationProcessorCore) ++cores;
    }
    return cores > 0 ? cores : 4;
}

QString query_cpu_name()
{
    QSettings reg("HKEY_LOCAL_MACHINE\\HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0",
                  QSettings::NativeFormat);
    return reg.value("ProcessorNameString").toString().trimmed();
}

QJsonArray query_dxgi_gpus()
{
    QJsonArray out;
    IDXGIFactory1 *factory = nullptr;
    if (FAILED(CreateDXGIFactory1(__uuidof(IDXGIFactory1), reinterpret_cast<void **>(&factory))) || !factory) {
        return out;
    }
    IDXGIAdapter1 *adapter = nullptr;
    for (UINT i = 0; factory->EnumAdapters1(i, &adapter) != DXGI_ERROR_NOT_FOUND; ++i) {
        DXGI_ADAPTER_DESC1 desc = {};
        if (SUCCEEDED(adapter->GetDesc1(&desc))) {
            if ((desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE) == 0) {
                QJsonObject o;
                o["name"] = QString::fromWCharArray(desc.Description).trimmed();
                o["vendor_id"] = static_cast<qint64>(desc.VendorId);
                o["device_id"] = static_cast<qint64>(desc.DeviceId);
                o["vram_mb"] = static_cast<qint64>(desc.DedicatedVideoMemory / (1024ULL * 1024ULL));
                out.append(o);
            }
        }
        adapter->Release();
    }
    factory->Release();
    return out;
}

bool is_hw_encoder_id(const QString &id)
{
    const QString l = id.toLower();
    return l.contains("nvenc") || l.contains("amf") || l.contains("qsv") || l.contains("vt");
}

QJsonArray query_obs_encoders()
{
    QJsonArray out;
    const char *eid = nullptr;
    for (size_t i = 0; obs_enum_encoder_types(i, &eid); ++i) {
        if (!eid || !*eid) continue;
        if (obs_get_encoder_type(eid) != OBS_ENCODER_VIDEO) continue;
        if ((obs_get_encoder_caps(eid) & OBS_ENCODER_CAP_DEPRECATED) != 0) continue;

        const QString id = QString::fromUtf8(eid);
        const char *codec = obs_get_encoder_codec(eid);
        const char *disp = obs_encoder_get_display_name(eid);

        QJsonArray props_arr;
        QJsonArray rc_arr;
        QJsonArray presets_arr;

        if (obs_properties_t *props = obs_get_encoder_properties(eid)) {
            for (obs_property_t *p = obs_properties_first(props); p; obs_property_next(&p)) {
                const char *pn = obs_property_name(p);
                if (!pn || !*pn) continue;
                const QString key = QString::fromUtf8(pn);
                props_arr.append(key);

                if (obs_property_get_type(p) == OBS_PROPERTY_LIST &&
                    obs_property_list_format(p) == OBS_COMBO_FORMAT_STRING) {
                    if (key == "rate_control") {
                        for (size_t j = 0; j < obs_property_list_item_count(p); ++j) {
                            if (const char *s = obs_property_list_item_string(p, j)) {
                                rc_arr.append(QString::fromUtf8(s));
                            }
                        }
                    } else if (key == "preset2" || key == "preset" || key == "target_usage") {
                        for (size_t j = 0; j < obs_property_list_item_count(p); ++j) {
                            if (const char *s = obs_property_list_item_string(p, j)) {
                                presets_arr.append(QString::fromUtf8(s));
                            }
                        }
                    }
                }
            }
            obs_properties_destroy(props);
        }

        QJsonObject o;
        o["id"] = id;
        o["codec"] = QString::fromUtf8(codec ? codec : "").toLower();
        o["display_name"] = QString::fromUtf8(disp && *disp ? disp : eid);
        o["is_hardware"] = is_hw_encoder_id(id);
        o["properties"] = props_arr;
        o["rate_controls"] = rc_arr;
        o["presets"] = presets_arr;
        out.append(o);
    }
    return out;
}

int parse_fps_from_config(config_t *prof)
{
    if (!prof) return 60;
    const int fps_type = static_cast<int>(config_get_int(prof, "Video", "FPSType"));
    if (fps_type == 1) {
        return std::clamp(static_cast<int>(config_get_int(prof, "Video", "FPSInt")), 10, 120);
    }
    if (fps_type == 2) {
        const double num = static_cast<double>(config_get_int(prof, "Video", "FPSNum"));
        const double den = std::max(1.0, static_cast<double>(config_get_int(prof, "Video", "FPSDen")));
        return std::clamp(static_cast<int>(std::round(num / den)), 10, 120);
    }
    const char *common = config_get_string(prof, "Video", "FPSCommon");
    if (common && *common) {
        const double val = QString::fromUtf8(common).toDouble();
        if (val > 0.0) return std::clamp(static_cast<int>(std::round(val)), 10, 120);
    }
    return 60;
}

bool list_contains_str(obs_property_t *p, const QString &val)
{
    for (size_t i = 0; i < obs_property_list_item_count(p); ++i) {
        const char *s = obs_property_list_item_string(p, i);
        if (s && val.compare(QString::fromUtf8(s), Qt::CaseInsensitive) == 0) return true;
    }
    return false;
}

QString first_list_str_matching(obs_property_t *p, const QStringList &candidates)
{
    for (const QString &cand : candidates) {
        if (list_contains_str(p, cand)) return cand;
    }
    return {};
}

} // namespace

QString read_text_file(const QString &path, bool *exists_out)
{
    QFile f(path);
    if (!f.exists() || !f.open(QIODevice::ReadOnly)) {
        if (exists_out) *exists_out = false;
        return {};
    }
    if (exists_out) *exists_out = true;
    return QString::fromUtf8(f.readAll());
}

QJsonObject probe_system_snapshot()
{
    MEMORYSTATUSEX mem = {};
    mem.dwLength = sizeof(mem);
    GlobalMemoryStatusEx(&mem);

    int mon_w = 1920, mon_h = 1080, mon_hz = 60;
    if (QScreen *scr = QGuiApplication::primaryScreen()) {
        const qreal dpr = scr->devicePixelRatio();
        mon_w = std::max(640, static_cast<int>(std::round(scr->geometry().width() * dpr)));
        mon_h = std::max(360, static_cast<int>(std::round(scr->geometry().height() * dpr)));
        mon_hz = std::max(30, static_cast<int>(std::round(scr->refreshRate())));
    }

    QJsonObject sys;
    sys["gpus"] = query_dxgi_gpus();
    sys["cpu_name"] = query_cpu_name();
    sys["cpu_cores"] = query_physical_cores();
    sys["cpu_threads"] = static_cast<int>(GetActiveProcessorCount(ALL_PROCESSOR_GROUPS));
    sys["ram_mb"] = static_cast<qint64>(mem.ullTotalPhys / (1024ULL * 1024ULL));
    sys["monitor_width"] = mon_w;
    sys["monitor_height"] = mon_h;
    sys["monitor_hz"] = mon_hz;
    sys["encoders"] = query_obs_encoders();
    return sys;
}

QJsonObject probe_current_profile()
{
    QJsonObject cur;
    char *pname = obs_frontend_get_current_profile();
    char *ppath = obs_frontend_get_current_profile_path();
    const QString profile_name = pname ? QString::fromUtf8(pname) : QString("Default");
    const QString profile_dir = ppath ? QString::fromUtf8(ppath) : QString();
    bfree(pname);
    bfree(ppath);

    cur["profile_name"] = profile_name;
    config_t *prof = obs_frontend_get_profile_config();

    const char *mode = prof ? config_get_string(prof, "Output", "Mode") : nullptr;
    const bool advanced = mode && std::strcmp(mode, "Advanced") == 0;
    cur["mode"] = advanced ? "Advanced" : "Simple";

    obs_video_info ovi = {};
    const bool has_ovi = obs_get_video_info(&ovi);
    int64_t base_cx = prof ? config_get_int(prof, "Video", "BaseCX") : 0;
    int64_t base_cy = prof ? config_get_int(prof, "Video", "BaseCY") : 0;
    int64_t out_cx = prof ? config_get_int(prof, "Video", "OutputCX") : 0;
    int64_t out_cy = prof ? config_get_int(prof, "Video", "OutputCY") : 0;
    if (base_cx <= 0) base_cx = has_ovi && ovi.base_width > 0 ? ovi.base_width : 1920;
    if (base_cy <= 0) base_cy = has_ovi && ovi.base_height > 0 ? ovi.base_height : 1080;
    if (out_cx <= 0) out_cx = has_ovi && ovi.output_width > 0 ? ovi.output_width : base_cx;
    if (out_cy <= 0) out_cy = has_ovi && ovi.output_height > 0 ? ovi.output_height : base_cy;
    cur["base_cx"] = static_cast<qint64>(base_cx);
    cur["base_cy"] = static_cast<qint64>(base_cy);
    cur["output_cx"] = static_cast<qint64>(out_cx);
    cur["output_cy"] = static_cast<qint64>(out_cy);
    cur["fps"] = parse_fps_from_config(prof);
    const char *scale = prof ? config_get_string(prof, "Video", "ScaleType") : nullptr;
    cur["scale_type"] = QString::fromUtf8(scale && *scale ? scale : "bicubic");

    cur["apply_service_settings"] = prof ? config_get_bool(prof, "AdvOut", "ApplyServiceSettings") : true;
    cur["ignore_recommended"] = prof ? config_get_bool(prof, "Stream1", "IgnoreRecommended") : false;
    cur["track_index"] = static_cast<qint64>(prof ? std::max<int64_t>(1, config_get_int(prof, "AdvOut", "TrackIndex")) : 1);
    cur["vod_track_index"] = static_cast<qint64>(prof ? std::max<int64_t>(1, config_get_int(prof, "AdvOut", "VodTrackIndex")) : 2);
    cur["vod_track_enabled"] = prof
        ? config_get_bool(prof, advanced ? "AdvOut" : "SimpleOutput", "VodTrackEnabled")
        : false;
    cur["track1_bitrate_kbps"] = static_cast<qint64>(prof
        ? config_get_int(prof, advanced ? "AdvOut" : "SimpleOutput", advanced ? "Track1Bitrate" : "ABitrate")
        : 160);
    if (cur["track1_bitrate_kbps"].toInt() <= 0) cur["track1_bitrate_kbps"] = 160;

    const QString rec_enc = QString::fromUtf8(prof ? config_get_string(prof, "AdvOut", "RecEncoder") : nullptr);
    const QString rec_fmt = QString::fromUtf8(prof ? config_get_string(prof, "AdvOut", "RecFormat2") : nullptr);
    cur["rec_encoder"] = rec_enc.isEmpty() ? "none" : rec_enc;
    cur["rec_format"] = rec_fmt.isEmpty() ? "mkv" : rec_fmt;
    cur["rec_tracks_mask"] = static_cast<qint64>(prof ? std::max<int64_t>(1, config_get_int(prof, "AdvOut", "RecTracks")) : 1);
    int64_t sr = prof ? config_get_int(prof, "Audio", "SampleRate") : 48000;
    cur["audio_sample_rate"] = static_cast<qint64>(sr > 0 ? sr : 48000);
    cur["audio_channels"] = QString::fromUtf8(prof ? config_get_string(prof, "Audio", "ChannelSetup") : "Stereo");

    QString stream_enc = QString::fromUtf8(prof
        ? config_get_string(prof, advanced ? "AdvOut" : "SimpleOutput", advanced ? "Encoder" : "StreamEncoder")
        : "obs_x264");
    QString stream_rc = "CBR";
    int stream_br = prof ? static_cast<int>(config_get_int(prof, "SimpleOutput", "VBitrate")) : 6000;
    if (stream_br <= 0) stream_br = 6000;

    if (advanced && !profile_dir.isEmpty()) {
        bool has_se = false;
        const QString raw_se = read_text_file(profile_dir + "/streamEncoder.json", &has_se);
        if (has_se) {
            const QJsonObject se = QJsonDocument::fromJson(raw_se.toUtf8()).object();
            if (se.contains("bitrate")) stream_br = se["bitrate"].toInt(stream_br);
            if (se.contains("rate_control")) stream_rc = se["rate_control"].toString(stream_rc);
        }
    }
    cur["stream_encoder"] = advanced
        ? (stream_enc.isEmpty() ? "obs_x264" : stream_enc)
        : QString("Simple (%1)").arg(stream_enc.isEmpty() ? "x264" : stream_enc);
    cur["stream_rate_control"] = stream_rc;
    cur["stream_bitrate_kbps"] = stream_br;

    // Active OBS streaming service (borrowed pointer — NEVER release!)
    QJsonObject svc_obj;
    if (obs_service_t *svc = obs_frontend_get_streaming_service()) {
        const char *sid = obs_service_get_id(svc);
        svc_obj["service_type"] = QString::fromUtf8(sid ? sid : "");
        if (obs_data_t *ss = obs_service_get_settings(svc)) {
            svc_obj["service_name"] = QString::fromUtf8(obs_data_get_string(ss, "service"));
            svc_obj["server_url"] = QString::fromUtf8(obs_data_get_string(ss, "server"));
            svc_obj["protocol"] = QString::fromUtf8(obs_data_get_string(ss, "protocol"));
            obs_data_release(ss);
        }
    }
    if (config_t *user = obs_frontend_get_user_config()) {
        svc_obj["custom_vod_enabled"] = config_get_bool(user, "General", "EnableCustomServerVodTrack");
    }

    // Optional integration: detect obs-multistream enabled secondary destinations
    if (char *cfg_dir = obs_module_config_path("")) {
        QString ms_cfg = QString::fromUtf8(cfg_dir);
        bfree(cfg_dir);
        ms_cfg.replace("obs-autoconfig", "obs-multistream");
        ms_cfg += "config.json";
        bool has_ms = false;
        const QString raw_ms = read_text_file(ms_cfg, &has_ms);
        if (has_ms) {
            const QJsonObject ms = QJsonDocument::fromJson(raw_ms.toUtf8()).object();
            int enabled_count = 0;
            bool needs_h264 = false;
            for (const auto &v : ms["destinations"].toArray()) {
                const QJsonObject d = v.toObject();
                if (!d["enabled"].toBool(true)) continue;
                ++enabled_count;
                const QString pid = d["platform_id"].toString().toLower();
                if (pid != "youtube" && pid != "cloudflare" && pid != "bilibili" && pid != "chzzk") {
                    needs_h264 = true;
                }
            }
            svc_obj["multistream_enabled_count"] = enabled_count;
            svc_obj["multistream_needs_h264"] = needs_h264;
        }
    }

    cur["service"] = svc_obj;
    return cur;
}

QJsonObject sanitize_encoder_json(const QString &encoder_id, const QJsonObject &desired)
{
    QJsonObject result;
    const QByteArray ba = encoder_id.toUtf8();
    obs_properties_t *props = obs_get_encoder_properties(ba.constData());
    if (!props) return desired;

    // Build lookup map of property names -> obs_property_t*
    for (obs_property_t *p = obs_properties_first(props); p; obs_property_next(&p)) {
        const char *pn = obs_property_name(p);
        if (!pn || !*pn) continue;
        const QString key = QString::fromUtf8(pn);
        const obs_property_type ptype = obs_property_get_type(p);

        QJsonValue val;
        bool has_val = false;
        if (desired.contains(key)) {
            val = desired.value(key);
            has_val = true;
        } else if (key == "psycho_aq" && desired.contains("adaptive_quantization")) {
            val = desired.value("adaptive_quantization");
            has_val = true;
        } else if (key == "adaptive_quantization" && desired.contains("psycho_aq")) {
            val = desired.value("psycho_aq");
            has_val = true;
        } else if (key == "bframes" && desired.contains("bf")) {
            val = desired.value("bf");
            has_val = true;
        } else if (key == "bf" && desired.contains("bframes")) {
            val = desired.value("bframes");
            has_val = true;
        } else if (key == "preset" && desired.contains("preset2")) {
            val = desired.value("preset2");
            has_val = true;
        } else if (key == "preset2" && desired.contains("preset")) {
            val = desired.value("preset");
            has_val = true;
        } else if (key == "ffmpeg_opts" && desired.contains("amf_opts")) {
            val = desired.value("amf_opts");
            has_val = true;
        } else if (key == "amf_opts" && desired.contains("ffmpeg_opts")) {
            val = desired.value("ffmpeg_opts");
            has_val = true;
        }
        if (!has_val) continue;

        if (ptype == OBS_PROPERTY_LIST && obs_property_list_format(p) == OBS_COMBO_FORMAT_STRING) {
            QString s = val.toString();
            if (!list_contains_str(p, s)) {
                if (key == "rate_control") {
                    const QString fb = first_list_str_matching(p, {s, "HQCBR", "CQP", "ICQ", "CRF", "CBR", "VBR"});
                    if (!fb.isEmpty()) s = fb;
                    else continue;
                } else {
                    continue;
                }
            }
            result[key] = s;
        } else if (ptype == OBS_PROPERTY_LIST && obs_property_list_format(p) == OBS_COMBO_FORMAT_INT) {
            result[key] = val.toInt();
        } else if (ptype == OBS_PROPERTY_BOOL) {
            result[key] = val.toBool();
        } else if (ptype == OBS_PROPERTY_INT) {
            result[key] = val.toInt();
        } else if (ptype == OBS_PROPERTY_FLOAT) {
            result[key] = val.toDouble();
        } else if (ptype == OBS_PROPERTY_TEXT) {
            result[key] = val.toString();
        }
    }

    obs_properties_destroy(props);
    return result;
}

} // namespace HardwareProbe
