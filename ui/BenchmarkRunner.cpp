#include "BenchmarkRunner.hpp"
#include "HardwareProbe.hpp"
#include "SvgIcon.hpp"
#include "autoconfig_ffi.h"

#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <winhttp.h>

#include <obs.h>

#include <QJsonArray>
#include <QJsonDocument>
#include <QMetaObject>

#include <algorithm>
#include <chrono>
#include <vector>

BenchmarkRunner::BenchmarkRunner(QObject *parent)
    : QObject(parent)
{}

BenchmarkRunner::~BenchmarkRunner()
{
    cancel();
    if (worker_.joinable()) worker_.join();
}

void BenchmarkRunner::start(const QJsonObject &config)
{
    if (running_.load()) return;
    if (worker_.joinable()) worker_.join();
    cancel_.store(false);
    running_.store(true);
    worker_ = std::thread(&BenchmarkRunner::run_thread, this, config);
}

void BenchmarkRunner::cancel()
{
    cancel_.store(true);
}

QJsonObject BenchmarkRunner::bench_encoder(const QString &enc_id, const QString &preset_label,
                                           const QJsonObject &sanitized_settings, int width, int height)
{
    QJsonObject res;
    res["encoder_id"] = enc_id;
    res["preset"] = preset_label;
    res["passed"] = false;
    res["skipped_pct"] = 100.0;
    res["fps_achieved"] = 0.0;
    res["avg_frame_ms"] = 0.0;

    video_t *video = obs_get_video();
    audio_t *audio = obs_get_audio();
    if (!video || !audio) return res;

    const uint32_t skipped_before = video_output_get_skipped_frames(video);
    const QByteArray eid = enc_id.toUtf8();
    const QByteArray json = QJsonDocument(sanitized_settings).toJson(QJsonDocument::Compact);

    obs_data_t *vs = obs_data_create_from_json(json.constData());
    if (!vs) vs = obs_data_create();
    obs_encoder_t *venc = obs_video_encoder_create(eid.constData(), "obs_ac_bench_v", vs, nullptr);
    obs_data_release(vs);

    obs_data_t *as = obs_data_create();
    obs_data_set_int(as, "bitrate", 128);
    obs_encoder_t *aenc = obs_audio_encoder_create("ffmpeg_aac", "obs_ac_bench_a", as, 0, nullptr);
    obs_data_release(as);

    obs_output_t *out = obs_output_create("null_output", "obs_ac_bench_out", nullptr, nullptr);
    if (!venc || !aenc || !out) {
        if (out) obs_output_release(out);
        if (venc) obs_encoder_release(venc);
        if (aenc) obs_encoder_release(aenc);
        return res;
    }

    obs_encoder_set_video(venc, video);
    if (width >= 640 && height >= 360) {
        obs_encoder_set_scaled_size(venc, static_cast<uint32_t>(width), static_cast<uint32_t>(height));
    }
    obs_encoder_set_audio(aenc, audio);
    obs_output_set_video_encoder(out, venc);
    obs_output_set_audio_encoder(out, aenc, 0);

    if (!obs_output_start(out)) {
        obs_output_release(out);
        obs_encoder_release(venc);
        obs_encoder_release(aenc);
        return res;
    }

    const auto start = std::chrono::steady_clock::now();
    while (!cancel_.load()) {
        std::this_thread::sleep_for(std::chrono::milliseconds(50));
        const auto elapsed = std::chrono::duration_cast<std::chrono::milliseconds>(
            std::chrono::steady_clock::now() - start).count();
        if (elapsed >= 1500) break;
    }

    const uint32_t encoded = obs_encoder_get_encoded_frames(venc);
    const uint32_t skipped_after = video_output_get_skipped_frames(video);
    const uint32_t skipped_delta = skipped_after >= skipped_before ? skipped_after - skipped_before : 0;
    const double total = static_cast<double>(encoded + skipped_delta);
    const double skipped_pct = total > 0.0 ? (static_cast<double>(skipped_delta) * 100.0) / total : 0.0;
    const double fps_achieved = obs_get_active_fps();
    const double avg_ms = static_cast<double>(obs_get_average_frame_time_ns()) / 1e6;

    obs_output_stop(out);
    for (int i = 0; i < 16 && obs_output_active(out); ++i) {
        std::this_thread::sleep_for(std::chrono::milliseconds(50));
    }
    if (obs_output_active(out)) obs_output_force_stop(out);

    obs_output_release(out);
    obs_encoder_release(venc);
    obs_encoder_release(aenc);

    res["fps_achieved"] = fps_achieved;
    res["skipped_pct"] = skipped_pct;
    res["avg_frame_ms"] = avg_ms;
    res["passed"] = (encoded > 0) && (skipped_pct <= 2.5);
    return res;
}

QJsonObject BenchmarkRunner::bench_upload(int extra_outputs)
{
    QJsonObject out;
    out["ok"] = false;

    HINTERNET session = WinHttpOpen(
        L"OBS-AutoConfig-Pro/1.0",
        WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
        WINHTTP_NO_PROXY_NAME,
        WINHTTP_NO_PROXY_BYPASS, 0);
    if (!session) return out;
    WinHttpSetTimeouts(session, 2500, 2500, 3000, 3000);

    HINTERNET connect = WinHttpConnect(session, L"speed.cloudflare.com", INTERNET_DEFAULT_HTTPS_PORT, 0);
    if (!connect) {
        WinHttpCloseHandle(session);
        return out;
    }

    auto post_bytes = [&](DWORD size, double *secs_out) -> bool {
        static const std::vector<char> kBuf(512 * 1024, 'A');
        const DWORD n = std::min<DWORD>(size, static_cast<DWORD>(kBuf.size()));
        HINTERNET req = WinHttpOpenRequest(
            connect, L"POST", L"/__up", nullptr,
            WINHTTP_NO_REFERER, WINHTTP_DEFAULT_ACCEPT_TYPES, WINHTTP_FLAG_SECURE);
        if (!req) return false;

        const auto t0 = std::chrono::steady_clock::now();
        BOOL ok = WinHttpSendRequest(
            req,
            L"Content-Type: application/octet-stream\r\n",
            static_cast<DWORD>(-1L),
            const_cast<char *>(kBuf.data()),
            n, n, 0);
        if (ok) ok = WinHttpReceiveResponse(req, nullptr);
        const auto t1 = std::chrono::steady_clock::now();

        bool good = false;
        if (ok) {
            DWORD status = 0;
            DWORD sz = sizeof(status);
            if (WinHttpQueryHeaders(req, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                                    WINHTTP_HEADER_NAME_BY_INDEX, &status, &sz, WINHTTP_NO_HEADER_INDEX) &&
                status >= 200 && status < 300) {
                if (secs_out) *secs_out = std::chrono::duration<double>(t1 - t0).count();
                good = true;
            }
        }
        WinHttpCloseHandle(req);
        return good;
    };

    // 1. Un-timed 4 KB warm-up POST to complete DNS + TCP + TLS 1.3 handshake before measuring.
    if (!cancel_.load()) {
        double warmup_s = 0.0;
        post_bytes(4 * 1024, &warmup_s);
    }

    QJsonArray samples;
    QJsonArray rtts;
    auto measure_ping = [&] {
        double ping_s = 0.0;
        if (post_bytes(1024, &ping_s) && ping_s > 0.0) {
            rtts.append(ping_s * 1000.0);
        }
    };

    // 2. Measure RTT on warm TLS socket, run up to 6x 512 KB upload bursts, measure RTT again.
    if (!cancel_.load()) measure_ping();

    constexpr DWORD kPayloadBytes = 512 * 1024;
    const auto overall_start = std::chrono::steady_clock::now();
    for (int burst = 0; burst < 6 && !cancel_.load(); ++burst) {
        const auto elapsed_all = std::chrono::duration_cast<std::chrono::milliseconds>(
            std::chrono::steady_clock::now() - overall_start).count();
        if (burst >= 2 && elapsed_all >= 3500) break;

        double secs = 0.0;
        if (post_bytes(kPayloadBytes, &secs) && secs > 0.005) {
            samples.append((static_cast<double>(kPayloadBytes) * 8.0) / (secs * 1e6));
        }
    }

    if (!cancel_.load()) measure_ping();

    WinHttpCloseHandle(connect);
    WinHttpCloseHandle(session);

    if (samples.isEmpty()) return out;

    QJsonObject in{
        {"samples_mbps", samples},
        {"rtt_ms", rtts},
        {"multistream_extra_outputs", extra_outputs},
    };
    const QString in_str = QString::fromUtf8(QJsonDocument(in).toJson(QJsonDocument::Compact));
    return SvgIcon::parse_json_obj(autoconfig_analyze_upload_json(in_str.toUtf8().constData()));
}

void BenchmarkRunner::run_thread(QJsonObject config)
{
    auto emit_prog = [this](int pct, const QString &stage) {
        QMetaObject::invokeMethod(this, [this, pct, stage] {
            emit progress_changed(pct, stage);
        }, Qt::QueuedConnection);
    };

    const QString enc_id = config["encoder_id"].toString("obs_x264");
    const int width = config["width"].toInt(1920);
    const int height = config["height"].toInt(1080);
    const int bitrate = config["bitrate_kbps"].toInt(6000);
    const bool test_net = config["test_network"].toBool(true);
    const int extra_out = config["multistream_extra_outputs"].toInt(0);

    QJsonObject desired = config["encoder_settings"].toObject();
    if (desired.isEmpty()) {
        desired["rate_control"] = "CBR";
        desired["bitrate"] = bitrate;
        desired["keyint_sec"] = 2;
    }
    const QJsonObject primary_clean = HardwareProbe::sanitize_encoder_json(enc_id, desired);

    auto extract_preset_label = [](const QJsonObject &obj) -> QString {
        for (const char *k : {"preset2", "preset", "target_usage"}) {
            if (obj.contains(k)) return obj[k].toString();
        }
        return "default";
    };

    const QString lower = enc_id.toLower();
    const QString primary_label = extract_preset_label(primary_clean);
    QString light_val;
    if (lower.contains("nvenc")) light_val = "p4";
    else if (lower.contains("amf")) light_val = "balanced";
    else if (lower.contains("qsv")) light_val = "TU5";
    else light_val = "superfast";

    emit_prog(10, QString("Testing %1 (%2) locally (no stream goes live)...").arg(enc_id, primary_label));
    QJsonArray enc_results;
    const QJsonObject first = bench_encoder(enc_id, primary_label, primary_clean, width, height);
    enc_results.append(first);

    if (!cancel_.load() && !first["passed"].toBool() && light_val != primary_label) {
        QJsonObject retry = desired;
        if (lower.contains("nvenc")) {
            retry["preset2"] = light_val;
            retry["preset"] = light_val;
            retry["lookahead"] = false;
            retry["multipass"] = "disabled";
        } else if (lower.contains("amf")) {
            retry["preset"] = light_val;
        } else if (lower.contains("qsv")) {
            retry["target_usage"] = light_val;
        } else {
            retry["preset"] = light_val;
        }
        const QJsonObject retry_clean = HardwareProbe::sanitize_encoder_json(enc_id, retry);
        emit_prog(35, QString("Retrying lighter preset (%1)...").arg(light_val));
        enc_results.append(bench_encoder(enc_id, light_val, retry_clean, width, height));
    }

    QJsonObject upload_res;
    bool network_tested = false;
    if (test_net && !cancel_.load()) {
        emit_prog(55, "Measuring sustained upload & jitter (~3.5s)...");
        const QJsonObject u = bench_upload(extra_out);
        if (u["ok"].toBool()) {
            upload_res = u["analysis"].toObject();
            network_tested = true;
        }
    }

    QJsonObject result;
    result["cancelled"] = cancel_.load();
    result["encoder_tests"] = enc_results;
    result["network_tested"] = network_tested;
    if (network_tested) result["upload"] = upload_res;

    emit_prog(100, cancel_.load() ? "Benchmark cancelled." : "Benchmark complete.");
    running_.store(false);
    QMetaObject::invokeMethod(this, [this, result] {
        emit finished(result);
    }, Qt::QueuedConnection);
}
