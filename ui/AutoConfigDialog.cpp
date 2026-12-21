#include "AutoConfigDialog.hpp"
#include "BenchmarkRunner.hpp"
#include "HardwareProbe.hpp"
#include "PlexusUi.hpp"
#include "ProfileApplier.hpp"
#include "SvgIcon.hpp"
#include "autoconfig_ffi.h"

#include <QDateTime>
#include <QFrame>
#include <QGridLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonDocument>
#include <QMessageBox>
#include <QSignalBlocker>
#include <QTimer>
#include <QVBoxLayout>

AutoConfigDialog::AutoConfigDialog(QWidget *parent)
    : QDialog(parent)
{
    setWindowTitle("Auto-Config Wizard (Advanced Mode)");
    setMinimumWidth(720);
    resize(760, 740);

    runner_ = new BenchmarkRunner(this);
    connect(runner_, &BenchmarkRunner::progress_changed, this, [this](int pct, const QString &stage) {
        bench_bar_->setValue(pct);
        bench_status_lbl_->setText(stage);
    });
    connect(runner_, &BenchmarkRunner::finished, this, &AutoConfigDialog::on_benchmark_finished);

    build_ui();
    refresh_probe_and_header();
    sync_controls_from_profile();
    populate_override_combos();
    update_backup_button();
    update_control_states();
    recompute_preview();
}

AutoConfigDialog::~AutoConfigDialog()
{
    if (runner_ && runner_->is_running()) {
        runner_->cancel();
    }
}

void AutoConfigDialog::set_group_expanded(QGroupBox *grp, QWidget *content, bool expanded)
{
    grp->setFlat(!expanded);
    grp->setMaximumHeight(expanded ? QWIDGETSIZE_MAX : 28);
    if (auto *lay = qobject_cast<QVBoxLayout *>(grp->layout())) {
        lay->setContentsMargins(10, expanded ? 6 : 0, 10, expanded ? 8 : 0);
    }
    content->setVisible(expanded);
}

void AutoConfigDialog::build_ui()
{
    const auto t = PlexusUi::tokens();
    auto *root = new QVBoxLayout(this);
    root->setContentsMargins(16, 14, 16, 14);
    root->setSpacing(10);

    // 1. Hardware & active destination header card
    auto *hw_card = new QFrame(this);
    hw_card->setObjectName("acHwCard");
    hw_card->setFrameShape(QFrame::NoFrame);
    hw_card->setAttribute(Qt::WA_StyledBackground, true);
    hw_card->setStyleSheet(PlexusUi::cardFrameStyle("acHwCard"));
    auto *hwl = new QGridLayout(hw_card);
    hwl->setContentsMargins(12, 10, 12, 10);
    hwl->setHorizontalSpacing(10);
    hwl->setVerticalSpacing(5);

    auto *gpu_ico = new QLabel(hw_card);
    gpu_ico->setPixmap(SvgIcon::ui_icon("gpu", 16, t.accent).pixmap(16, 16));
    gpu_ico->setStyleSheet("background: transparent; border: none;");
    hw_gpu_lbl_ = new QLabel("Detecting GPU...", hw_card);
    hw_gpu_lbl_->setStyleSheet(QString("font-size: 12px; font-weight: 700; color: %1; background: transparent; border: none;")
        .arg(PlexusUi::css(t.text)));

    auto *cpu_ico = new QLabel(hw_card);
    cpu_ico->setPixmap(SvgIcon::ui_icon("cpu", 16, t.muted).pixmap(16, 16));
    cpu_ico->setStyleSheet("background: transparent; border: none;");
    hw_cpu_lbl_ = new QLabel("Detecting CPU && RAM...", hw_card);
    hw_cpu_lbl_->setStyleSheet(PlexusUi::mutedStyle(11));

    hw_dest_pill_ = new QLabel(hw_card);
    hw_dest_pill_->setStyleSheet(PlexusUi::pillStyle(t.accent));
    hw_ms_pill_ = new QLabel(hw_card);
    hw_ms_pill_->setStyleSheet(PlexusUi::pillStyle(t.warn));
    hw_ms_pill_->setVisible(false);

    auto *refresh_btn = new QPushButton("Re-scan", hw_card);
    refresh_btn->setIcon(SvgIcon::ui_icon("refresh", 12, t.text));
    refresh_btn->setIconSize(QSize(12, 12));
    refresh_btn->setFixedHeight(26);
    refresh_btn->setStyleSheet(PlexusUi::compactActionButtonStyle());
    connect(refresh_btn, &QPushButton::clicked, this, [this] {
        refresh_probe_and_header();
        sync_controls_from_profile();
        populate_override_combos();
        update_backup_button();
        update_control_states();
        recompute_preview();
    });

    hwl->addWidget(gpu_ico, 0, 0);
    hwl->addWidget(hw_gpu_lbl_, 0, 1);
    hwl->addWidget(hw_dest_pill_, 0, 2);
    hwl->addWidget(hw_ms_pill_, 0, 3);
    hwl->addWidget(refresh_btn, 0, 4, 2, 1, Qt::AlignVCenter);
    hwl->addWidget(cpu_ico, 1, 0);
    hwl->addWidget(hw_cpu_lbl_, 1, 1, 1, 3);
    hwl->setColumnStretch(1, 1);
    root->addWidget(hw_card);

    // 2. Two-click intent options
    auto *intent_form = PlexusUi::make_form();

    style_combo_ = new QComboBox(this);
    style_combo_->addItem("Balanced / Variety Gaming (Recommended)", "BalancedGaming");
    style_combo_->addItem("Fast-Paced FPS / High Motion", "FastPacedFps");
    style_combo_->addItem("Chill / Just Chatting / Art", "ChillJustChatting");
    PlexusUi::configure_combo(style_combo_, 320);

    target_combo_ = new QComboBox(this);
    target_combo_->addItem("Stream + Recording (Advanced Mode)", "StreamAndRecording");
    target_combo_->addItem("Streaming Only (Advanced Mode)", "StreamingOnly");
    target_combo_->addItem("Recording Only (Advanced Mode)", "RecordingOnly");
    PlexusUi::configure_combo(target_combo_, 280);

    rec_mode_combo_ = new QComboBox(this);
    rec_mode_combo_->addItem("Separate Quality CQP (AV1/HEVC/H.264, MKV)", "QualityCqp");
    rec_mode_combo_->addItem("Zero-Overhead (Share Stream Encoder)", "ShareStreamEncoder");
    PlexusUi::configure_combo(rec_mode_combo_, 300);

    ignore_caps_chk_ = new QCheckBox("Ignore platform bitrate caps (safe muxed ceiling — e.g. 7,700–7,800 Kbps on Twitch)", this);

    auto *vod_row = new QHBoxLayout;
    vod_row->setContentsMargins(0, 0, 0, 0);
    vod_row->setSpacing(8);
    vod_chk_ = new QCheckBox("Enable Twitch VOD Track (keeps music off VODs):", this);
    vod_chk_->setChecked(true);
    vod_track_combo_ = new QComboBox(this);
    for (int tr : {2, 3, 4, 5, 6, 1}) {
        vod_track_combo_->addItem(QString("Track %1").arg(tr), tr);
    }
    vod_track_combo_->setFixedWidth(110);
    vod_row->addWidget(vod_chk_);
    vod_row->addWidget(vod_track_combo_);
    vod_row->addStretch();

    ms_compat_chk_ = new QCheckBox("Keep OBS Multistream zero-copy compatibility (H.264 && shared upload)", this);
    ms_compat_chk_->setChecked(true);
    ms_compat_chk_->setVisible(false);

    intent_form->addRow("Content style:", style_combo_);
    intent_form->addRow("Optimize:", target_combo_);
    intent_form->addRow("Recording:", rec_mode_combo_);
    intent_form->addRow("", ignore_caps_chk_);
    intent_form->addRow("", vod_row);
    intent_form->addRow("", ms_compat_chk_);
    root->addLayout(intent_form);

    // 3. Quick ~6s benchmark strip
    auto *bench_card = new QFrame(this);
    bench_card->setObjectName("acBenchCard");
    bench_card->setFrameShape(QFrame::NoFrame);
    bench_card->setAttribute(Qt::WA_StyledBackground, true);
    bench_card->setStyleSheet(PlexusUi::cardFrameStyle("acBenchCard", true));
    auto *bl = new QVBoxLayout(bench_card);
    bl->setContentsMargins(12, 9, 12, 9);
    bl->setSpacing(6);

    auto *brow = new QHBoxLayout;
    brow->setSpacing(8);
    bench_btn_ = new QPushButton("Run Quick Benchmark (~6s)", bench_card);
    bench_btn_->setIcon(SvgIcon::ui_icon("bolt", 13, t.onAccent));
    bench_btn_->setIconSize(QSize(13, 13));
    bench_btn_->setFixedHeight(28);
    bench_btn_->setStyleSheet(PlexusUi::accentButtonStyle());
    connect(bench_btn_, &QPushButton::clicked, this, &AutoConfigDialog::on_run_benchmark);

    bench_net_chk_ = new QCheckBox("Include upload && jitter test", bench_card);
    bench_net_chk_->setChecked(true);

    auto *man_lbl = new QLabel("Manual upload:", bench_card);
    man_lbl->setStyleSheet(PlexusUi::mutedStyle(11));
    manual_upload_spin_ = new QSpinBox(bench_card);
    manual_upload_spin_->setRange(0, 1000);
    manual_upload_spin_->setSpecialValueText("Auto");
    manual_upload_spin_->setSuffix(" Mbps");
    manual_upload_spin_->setMaximumWidth(115);

    brow->addWidget(bench_btn_);
    brow->addWidget(bench_net_chk_);
    brow->addStretch();
    brow->addWidget(man_lbl);
    brow->addWidget(manual_upload_spin_);
    bl->addLayout(brow);

    bench_bar_ = new QProgressBar(bench_card);
    bench_bar_->setRange(0, 100);
    bench_bar_->setValue(0);
    bench_bar_->setTextVisible(false);
    bench_bar_->setFixedHeight(6);
    bench_bar_->setVisible(false);
    bench_bar_->setStyleSheet(PlexusUi::progressBarStyle());
    bl->addWidget(bench_bar_);

    bench_status_lbl_ = new QLabel(
        "Runs a local null-output encoder test (never goes live!) + optional Cloudflare HTTPS upload probe.",
        bench_card);
    bench_status_lbl_->setWordWrap(true);
    bench_status_lbl_->setStyleSheet(PlexusUi::mutedStyle(10));
    bl->addWidget(bench_status_lbl_);
    root->addWidget(bench_card);

    // 4. Collapsible Fine-Tune Overrides
    ovr_group_ = new QGroupBox("Fine-tune overrides (optional)", this);
    ovr_group_->setCheckable(true);
    ovr_group_->setChecked(false);
    ovr_group_->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Maximum);
    auto *ogl = new QVBoxLayout(ovr_group_);
    ogl->setContentsMargins(10, 0, 10, 0);
    ovr_content_ = new QWidget(ovr_group_);
    auto *og = new QGridLayout(ovr_content_);
    og->setContentsMargins(0, 2, 0, 0);
    og->setHorizontalSpacing(12);
    og->setVerticalSpacing(7);

    ovr_stream_enc_ = new QComboBox(ovr_content_);
    ovr_res_ = new QComboBox(ovr_content_);
    ovr_res_->addItem("Auto (BPP optimal)", 0);
    for (const auto &wh : {std::pair{2560, 1440}, std::pair{1920, 1080}, std::pair{1664, 936},
                          std::pair{1536, 864}, std::pair{1280, 720}}) {
        ovr_res_->addItem(QString("%1 x %2").arg(wh.first).arg(wh.second), (wh.first << 16) | wh.second);
    }
    ovr_fps_ = new QComboBox(ovr_content_);
    ovr_fps_->addItem("Auto", 0);
    ovr_fps_->addItem("60 fps", 60);
    ovr_fps_->addItem("30 fps", 30);

    ovr_bitrate_ = new QSpinBox(ovr_content_);
    ovr_bitrate_->setRange(0, 40000);
    ovr_bitrate_->setSingleStep(500);
    ovr_bitrate_->setSpecialValueText("Auto");
    ovr_bitrate_->setSuffix(" Kbps");

    ovr_audio_br_ = new QComboBox(ovr_content_);
    ovr_audio_br_->addItem("Auto", 0);
    for (int b : {128, 160, 192, 256, 320}) ovr_audio_br_->addItem(QString("%1 Kbps").arg(b), b);

    ovr_stream_track_ = new QComboBox(ovr_content_);
    ovr_stream_track_->addItem("Auto (current)", 0);
    for (int tr = 1; tr <= 6; ++tr) {
        ovr_stream_track_->addItem(QString("Track %1").arg(tr), tr);
    }

    ovr_rec_enc_ = new QComboBox(ovr_content_);
    ovr_rec_cqp_ = new QSpinBox(ovr_content_);
    ovr_rec_cqp_->setRange(0, 32);
    ovr_rec_cqp_->setSpecialValueText("Auto");

    ovr_rec_tracks_ = new QComboBox(ovr_content_);
    ovr_rec_tracks_->addItem("Auto (Live + VOD)", 0);
    ovr_rec_tracks_->addItem("Track 1 only", 1);
    ovr_rec_tracks_->addItem("Tracks 1 + 2", 3);
    ovr_rec_tracks_->addItem("Tracks 1 + 6", 33);
    ovr_rec_tracks_->addItem("Tracks 1 - 4", 15);
    ovr_rec_tracks_->addItem("Tracks 1 - 6 (all)", 63);

    ovr_rec_format_ = new QComboBox(ovr_content_);
    ovr_rec_format_->addItem("Auto (MKV)", "");
    ovr_rec_format_->addItem("MKV (crash-safe)", "mkv");
    ovr_rec_format_->addItem("Hybrid MP4 (OBS 30+)", "hybrid_mp4");
    ovr_rec_format_->addItem("Standard MP4", "mp4");

    og->addWidget(new QLabel("Stream encoder:", ovr_content_), 0, 0);
    og->addWidget(ovr_stream_enc_, 0, 1);
    og->addWidget(new QLabel("Resolution:", ovr_content_), 0, 2);
    og->addWidget(ovr_res_, 0, 3);
    og->addWidget(new QLabel("FPS:", ovr_content_), 1, 0);
    og->addWidget(ovr_fps_, 1, 1);
    og->addWidget(new QLabel("Bitrate:", ovr_content_), 1, 2);
    og->addWidget(ovr_bitrate_, 1, 3);
    og->addWidget(new QLabel("Audio bitrate:", ovr_content_), 2, 0);
    og->addWidget(ovr_audio_br_, 2, 1);
    og->addWidget(new QLabel("Record encoder:", ovr_content_), 2, 2);
    og->addWidget(ovr_rec_enc_, 2, 3);
    og->addWidget(new QLabel("Record CQP/CRF:", ovr_content_), 3, 0);
    og->addWidget(ovr_rec_cqp_, 3, 1);
    og->addWidget(new QLabel("Record tracks:", ovr_content_), 3, 2);
    og->addWidget(ovr_rec_tracks_, 3, 3);
    og->addWidget(new QLabel("Stream audio track:", ovr_content_), 4, 0);
    og->addWidget(ovr_stream_track_, 4, 1);
    og->addWidget(new QLabel("Record format:", ovr_content_), 4, 2);
    og->addWidget(ovr_rec_format_, 4, 3);
    og->setColumnStretch(1, 1);
    og->setColumnStretch(3, 1);

    ogl->addWidget(ovr_content_);
    set_group_expanded(ovr_group_, ovr_content_, false);
    connect(ovr_group_, &QGroupBox::toggled, this, [this](bool on) {
        set_group_expanded(ovr_group_, ovr_content_, on);
        if (!on) {
            QSignalBlocker b1(ovr_stream_enc_), b2(ovr_res_), b3(ovr_fps_), b4(ovr_bitrate_),
                b5(ovr_audio_br_), b6(ovr_rec_enc_), b7(ovr_rec_cqp_), b8(ovr_rec_tracks_),
                b9(ovr_stream_track_), b10(ovr_rec_format_);
            ovr_stream_enc_->setCurrentIndex(0);
            ovr_res_->setCurrentIndex(0);
            ovr_fps_->setCurrentIndex(0);
            ovr_bitrate_->setValue(0);
            ovr_audio_br_->setCurrentIndex(0);
            ovr_stream_track_->setCurrentIndex(0);
            ovr_rec_enc_->setCurrentIndex(0);
            ovr_rec_cqp_->setValue(0);
            ovr_rec_tracks_->setCurrentIndex(0);
            ovr_rec_format_->setCurrentIndex(0);
            recompute_preview();
        }
        QTimer::singleShot(0, this, [this] { adjustSize(); });
    });
    root->addWidget(ovr_group_);

    // 5. Live Before -> After Preview
    auto *prev_head = new QHBoxLayout;
    summary_lbl_ = new QLabel("Recommended Advanced Settings", this);
    summary_lbl_->setStyleSheet(QString("font-size: 12px; font-weight: 700; color: %1; background: transparent;")
        .arg(PlexusUi::css(t.text)));
    quality_pill_ = new QLabel(this);
    quality_pill_->setStyleSheet(PlexusUi::pillStyle(t.ok));
    prev_head->addWidget(summary_lbl_, 1);
    prev_head->addWidget(quality_pill_);
    root->addLayout(prev_head);

    reasons_lbl_ = new QLabel(this);
    reasons_lbl_->setWordWrap(true);
    reasons_lbl_->setStyleSheet(PlexusUi::mutedStyle(10));
    root->addWidget(reasons_lbl_);

    diff_table_ = new QTableWidget(0, 3, this);
    diff_table_->setHorizontalHeaderLabels({"Setting", "Current", "Recommended (Advanced)"});
    diff_table_->verticalHeader()->setVisible(false);
    diff_table_->setEditTriggers(QAbstractItemView::NoEditTriggers);
    diff_table_->setSelectionMode(QAbstractItemView::NoSelection);
    diff_table_->setFocusPolicy(Qt::NoFocus);
    diff_table_->setAlternatingRowColors(false);
    diff_table_->setMinimumHeight(210);
    diff_table_->horizontalHeader()->setSectionResizeMode(0, QHeaderView::ResizeToContents);
    diff_table_->horizontalHeader()->setSectionResizeMode(1, QHeaderView::Stretch);
    diff_table_->horizontalHeader()->setSectionResizeMode(2, QHeaderView::Stretch);
    diff_table_->setStyleSheet(PlexusUi::tableStyle());
    root->addWidget(diff_table_, 1);

    // 6. Footer
    auto *foot = new QHBoxLayout;
    foot->setSpacing(8);
    restore_btn_ = new QPushButton("Restore Previous Backup", this);
    restore_btn_->setIcon(SvgIcon::ui_icon("undo", 12, t.warn));
    restore_btn_->setIconSize(QSize(12, 12));
    restore_btn_->setFixedHeight(30);
    restore_btn_->setStyleSheet(PlexusUi::tintButtonStyle(t.warn));
    connect(restore_btn_, &QPushButton::clicked, this, &AutoConfigDialog::on_restore);

    apply_btn_ = new QPushButton("Apply Advanced Settings", this);
    apply_btn_->setIcon(SvgIcon::ui_icon("check", 13, t.onAccent));
    apply_btn_->setIconSize(QSize(13, 13));
    apply_btn_->setFixedHeight(30);
    apply_btn_->setStyleSheet(PlexusUi::accentButtonStyle());
    connect(apply_btn_, &QPushButton::clicked, this, &AutoConfigDialog::on_apply);

    auto *close_btn = new QPushButton("Close", this);
    close_btn->setFixedHeight(30);
    close_btn->setStyleSheet(PlexusUi::compactActionButtonStyle());
    connect(close_btn, &QPushButton::clicked, this, &QDialog::accept);

    auto *ver_lbl = new QLabel(QString::fromUtf8("Plexus Forge \xc2\xb7 v1.0.2"), this);
    ver_lbl->setStyleSheet(PlexusUi::mutedStyle(10));

    foot->addWidget(restore_btn_);
    foot->addWidget(ver_lbl);
    foot->addStretch();
    foot->addWidget(apply_btn_);
    foot->addWidget(close_btn);
    root->addLayout(foot);

    // Reactive preview updates
    auto re = [this] { recompute_preview(); };
    connect(style_combo_, &QComboBox::currentIndexChanged, this, re);
    connect(target_combo_, &QComboBox::currentIndexChanged, this, [this] {
        update_control_states();
        recompute_preview();
    });
    connect(rec_mode_combo_, &QComboBox::currentIndexChanged, this, re);
    connect(ignore_caps_chk_, &QCheckBox::toggled, this, re);
    connect(vod_chk_, &QCheckBox::toggled, this, [this] {
        update_control_states();
        recompute_preview();
    });
    connect(vod_track_combo_, &QComboBox::currentIndexChanged, this, re);
    connect(ms_compat_chk_, &QCheckBox::toggled, this, re);
    connect(manual_upload_spin_, &QSpinBox::valueChanged, this, re);
    connect(ovr_stream_enc_, &QComboBox::currentIndexChanged, this, re);
    connect(ovr_res_, &QComboBox::currentIndexChanged, this, re);
    connect(ovr_fps_, &QComboBox::currentIndexChanged, this, re);
    connect(ovr_bitrate_, &QSpinBox::valueChanged, this, re);
    connect(ovr_audio_br_, &QComboBox::currentIndexChanged, this, re);
    connect(ovr_stream_track_, &QComboBox::currentIndexChanged, this, re);
    connect(ovr_rec_enc_, &QComboBox::currentIndexChanged, this, re);
    connect(ovr_rec_cqp_, &QSpinBox::valueChanged, this, re);
    connect(ovr_rec_tracks_, &QComboBox::currentIndexChanged, this, re);
    connect(ovr_rec_format_, &QComboBox::currentIndexChanged, this, re);
}

void AutoConfigDialog::refresh_probe_and_header()
{
    system_ = HardwareProbe::probe_system_snapshot();
    current_ = HardwareProbe::probe_current_profile();

    const QJsonArray gpus = system_["gpus"].toArray();
    if (!gpus.isEmpty()) {
        const QJsonObject g = gpus[0].toObject();
        hw_gpu_lbl_->setText(QString("%1  (%2 GB VRAM)")
            .arg(g["name"].toString())
            .arg(g["vram_mb"].toDouble() / 1024.0, 0, 'f', 1));
    } else {
        hw_gpu_lbl_->setText("Software / CPU Encoding");
    }
    hw_cpu_lbl_->setText(QString::fromUtf8("%1 \xc2\xb7 %2C/%3T \xc2\xb7 %4 GB RAM \xc2\xb7 %5x%6 @ %7 Hz")
        .arg(system_["cpu_name"].toString("CPU"))
        .arg(system_["cpu_cores"].toInt())
        .arg(system_["cpu_threads"].toInt())
        .arg(qRound(system_["ram_mb"].toDouble() / 1024.0))
        .arg(system_["monitor_width"].toInt())
        .arg(system_["monitor_height"].toInt())
        .arg(system_["monitor_hz"].toInt()));

    const QJsonObject svc = current_["service"].toObject();
    const QString sname = svc["service_name"].toString();
    hw_dest_pill_->setText(sname.isEmpty() ? "Custom / RTMP" : sname);

    const int ms_count = svc["multistream_enabled_count"].toInt(0);
    hw_ms_pill_->setVisible(ms_count > 0);
    ms_compat_chk_->setVisible(ms_count > 0);
    if (ms_count > 0) {
        hw_ms_pill_->setText(QString("+%1 Multistream").arg(ms_count));
    }
}

void AutoConfigDialog::sync_controls_from_profile()
{
    const QSignalBlocker b1(ignore_caps_chk_), b2(vod_chk_), b3(vod_track_combo_);
    ignore_caps_chk_->setChecked(current_["ignore_recommended"].toBool(false));

    const int live_track = qBound(1, current_["track_index"].toInt(1), 6);
    int vod_track = qBound(1, current_["vod_track_index"].toInt(2), 6);
    if (vod_track == live_track) {
        vod_track = (live_track == 2) ? 1 : 2;
    }
    const int idx = vod_track_combo_->findData(vod_track);
    if (idx >= 0) vod_track_combo_->setCurrentIndex(idx);

    if (current_["mode"].toString() == "Advanced") {
        vod_chk_->setChecked(current_["vod_track_enabled"].toBool(false));
    } else {
        vod_chk_->setChecked(true);
    }
}

void AutoConfigDialog::update_control_states()
{
    const QString target = target_combo_->currentData().toString();
    const bool has_stream = (target != "RecordingOnly");
    const bool has_rec = (target != "StreamingOnly");
    rec_mode_combo_->setEnabled(has_stream && has_rec);
    ignore_caps_chk_->setEnabled(has_stream);
    vod_chk_->setEnabled(has_stream);
    vod_track_combo_->setEnabled(has_stream && vod_chk_->isChecked());
}

void AutoConfigDialog::populate_override_combos()
{
    const QSignalBlocker b1(ovr_stream_enc_), b2(ovr_rec_enc_);
    ovr_stream_enc_->clear();
    ovr_rec_enc_->clear();
    ovr_stream_enc_->addItem("Auto (best HW encoder)", "");
    ovr_rec_enc_->addItem("Auto (best AV1/HEVC/H.264)", "");
    for (const auto &v : system_["encoders"].toArray()) {
        const QJsonObject e = v.toObject();
        const QString lbl = QString("%1 — %2").arg(e["codec"].toString().toUpper(), e["display_name"].toString());
        ovr_stream_enc_->addItem(lbl, e["id"].toString());
        ovr_rec_enc_->addItem(lbl, e["id"].toString());
    }
}

void AutoConfigDialog::update_backup_button()
{
    const QJsonObject st = ProfileApplier::backup_status_for_current_profile();
    const bool exists = st["exists"].toBool(false);
    restore_btn_->setEnabled(exists);
    if (exists) {
        const QDateTime dt = QDateTime::fromSecsSinceEpoch(st["created_unix_sec"].toInteger());
        restore_btn_->setToolTip(QString("Restore backup from %1").arg(dt.toString("yyyy-MM-dd hh:mm:ss")));
    } else {
        restore_btn_->setToolTip("A backup is saved automatically the first time you click Apply.");
    }
}

void AutoConfigDialog::recompute_preview()
{
    update_control_states();

    QJsonObject intent{
        {"content_style", style_combo_->currentData().toString()},
        {"optimize_target", target_combo_->currentData().toString()},
        {"recording_mode", rec_mode_combo_->currentData().toString()},
        {"ignore_platform_caps", ignore_caps_chk_->isChecked()},
        {"enable_vod_track", vod_chk_->isChecked()},
        {"vod_track_index", vod_track_combo_->currentData().toInt() > 0 ? vod_track_combo_->currentData().toInt() : 2},
        {"multistream_compat", ms_compat_chk_->isChecked()},
    };

    QJsonObject bench;
    if (benchmark_.contains("upload")) bench["upload"] = benchmark_["upload"];
    if (benchmark_.contains("encoder_tests")) bench["encoder_tests"] = benchmark_["encoder_tests"];
    if (manual_upload_spin_->value() > 0) {
        bench["manual_upload_mbps"] = static_cast<double>(manual_upload_spin_->value());
    }

    QJsonObject ovr;
    if (!ovr_stream_enc_->currentData().toString().isEmpty()) {
        ovr["stream_encoder_id"] = ovr_stream_enc_->currentData().toString();
    }
    if (const int packed = ovr_res_->currentData().toInt(); packed > 0) {
        ovr["stream_width"] = packed >> 16;
        ovr["stream_height"] = packed & 0xFFFF;
    }
    if (ovr_fps_->currentData().toInt() > 0) ovr["fps"] = ovr_fps_->currentData().toInt();
    if (ovr_bitrate_->value() > 0) ovr["stream_bitrate_kbps"] = ovr_bitrate_->value();
    if (ovr_audio_br_->currentData().toInt() > 0) ovr["audio_bitrate_kbps"] = ovr_audio_br_->currentData().toInt();
    if (ovr_stream_track_->currentData().toInt() > 0) ovr["stream_track_index"] = ovr_stream_track_->currentData().toInt();
    if (!ovr_rec_enc_->currentData().toString().isEmpty()) {
        ovr["rec_encoder_id"] = ovr_rec_enc_->currentData().toString();
    }
    if (ovr_rec_cqp_->value() > 0) ovr["rec_cqp"] = ovr_rec_cqp_->value();
    if (ovr_rec_tracks_->currentData().toInt() > 0) ovr["rec_tracks_mask"] = ovr_rec_tracks_->currentData().toInt();
    if (!ovr_rec_format_->currentData().toString().isEmpty()) {
        ovr["rec_format"] = ovr_rec_format_->currentData().toString();
    }

    QJsonObject req{
        {"system", system_},
        {"current", current_},
        {"intent", intent},
        {"benchmark", bench},
        {"overrides", ovr},
    };
    const QString payload = QString::fromUtf8(QJsonDocument(req).toJson(QJsonDocument::Compact));
    const QJsonObject resp = SvgIcon::parse_json_obj(autoconfig_recommend_json(payload.toUtf8().constData()));
    if (!resp["ok"].toBool()) return;

    latest_rec_ = resp["recommendation"].toObject();
    const QJsonObject plan = latest_rec_["plan"].toObject();
    const QString gpu_sum = latest_rec_["gpu_summary"].toString();
    if (!gpu_sum.isEmpty()) hw_gpu_lbl_->setText(gpu_sum);

    const auto t = PlexusUi::tokens();
    if (!plan["apply_stream"].toBool(true)) {
        summary_lbl_->setText(QString::fromUtf8("Recommended Recording (Advanced) \xc2\xb7 %1 (%2)")
            .arg(plan["rec_encoder_id"].toString(),
                 plan["rec_format"].toString("mkv").toUpper()));
        quality_pill_->setText("Native Canvas CQP");
        quality_pill_->setStyleSheet(PlexusUi::pillStyle(t.ok));
    } else {
        const double eff_bpp = latest_rec_["effective_bpp"].toDouble();
        const QString qlabel = latest_rec_["quality_label"].toString();
        const QColor qcol = eff_bpp >= 0.060 ? t.ok : (eff_bpp >= 0.048 ? t.warn : t.err);
        quality_pill_->setText(QString::fromUtf8("%1 eff. BPP \xc2\xb7 %2").arg(eff_bpp, 0, 'f', 3).arg(qlabel));
        quality_pill_->setStyleSheet(PlexusUi::pillStyle(qcol));

        summary_lbl_->setText(QString::fromUtf8("Recommended for %1 (%2) \xc2\xb7 %3 %4 Kbps")
            .arg(latest_rec_["platform_name"].toString(),
                 latest_rec_["protocol"].toString(),
                 latest_rec_["stream_codec"].toString())
            .arg(latest_rec_["stream_bitrate_kbps"].toInt()));
    }

    QStringList bullets;
    for (const auto &v : latest_rec_["reasons"].toArray()) bullets.append(QString::fromUtf8("\xe2\x80\xa2 ") + v.toString());
    for (const auto &v : latest_rec_["warnings"].toArray()) bullets.append(QString::fromUtf8("\xe2\x9a\xa0 ") + v.toString());
    reasons_lbl_->setText(bullets.join("\n"));

    const QJsonArray diff = latest_rec_["diff"].toArray();
    diff_table_->setRowCount(diff.size());
    for (int i = 0; i < diff.size(); ++i) {
        const QJsonObject row = diff[i].toObject();
        const bool changed = row["changed"].toBool();
        auto *it0 = new QTableWidgetItem(row["setting"].toString());
        auto *it1 = new QTableWidgetItem(row["before"].toString());
        auto *it2 = new QTableWidgetItem(row["after"].toString());
        it1->setForeground(changed ? t.muted : t.faint);
        it2->setForeground(changed ? t.ok : t.text);
        if (changed) {
            QFont f = it2->font();
            f.setBold(true);
            it2->setFont(f);
        }
        diff_table_->setItem(i, 0, it0);
        diff_table_->setItem(i, 1, it1);
        diff_table_->setItem(i, 2, it2);
    }
}

void AutoConfigDialog::on_run_benchmark()
{
    if (runner_->is_running()) {
        runner_->cancel();
        bench_btn_->setEnabled(false);
        return;
    }
    if (ProfileApplier::is_obs_output_busy()) {
        QMessageBox::information(this, "Stop outputs first",
                                 "Stop streaming/recording before running the local encoder benchmark.");
        return;
    }

    const QJsonObject plan = latest_rec_["plan"].toObject();
    const QJsonObject vid = plan["video"].toObject();
    const QJsonObject svc = current_["service"].toObject();
    const bool bench_stream = plan["apply_stream"].toBool(true);

    QJsonObject cfg{
        {"encoder_id", bench_stream ? plan["stream_encoder_id"].toString("obs_x264")
                                    : plan["rec_encoder_id"].toString("obs_x264")},
        {"encoder_settings", bench_stream ? plan["stream_encoder_settings"].toObject()
                                          : plan["rec_encoder_settings"].toObject()},
        {"width", bench_stream ? vid["stream_cx"].toInt(1920) : vid["output_cx"].toInt(1920)},
        {"height", bench_stream ? vid["stream_cy"].toInt(1080) : vid["output_cy"].toInt(1080)},
        {"bitrate_kbps", latest_rec_["stream_bitrate_kbps"].toInt(6000)},
        {"test_network", bench_stream && bench_net_chk_->isChecked()},
        {"multistream_extra_outputs", ms_compat_chk_->isChecked() ? svc["multistream_enabled_count"].toInt(0) : 0},
    };

    bench_bar_->setVisible(true);
    bench_bar_->setValue(5);
    bench_btn_->setText("Cancel");
    apply_btn_->setEnabled(false);
    runner_->start(cfg);
}

void AutoConfigDialog::on_benchmark_finished(const QJsonObject &result)
{
    const auto t = PlexusUi::tokens();
    bench_btn_->setText("Run Quick Benchmark (~6s)");
    bench_btn_->setIcon(SvgIcon::ui_icon("bolt", 13, t.onAccent));
    bench_btn_->setEnabled(true);
    apply_btn_->setEnabled(true);

    if (result["cancelled"].toBool()) {
        bench_status_lbl_->setText("Benchmark cancelled.");
        return;
    }
    benchmark_ = result;

    QStringList parts;
    const QJsonArray et = result["encoder_tests"].toArray();
    if (!et.isEmpty()) {
        const QJsonObject last = et.last().toObject();
        parts.append(QString("%1 %2: %3 (%4% skipped)")
            .arg(last["encoder_id"].toString(),
                 last["preset"].toString(),
                 last["passed"].toBool() ? "PASS" : "TIGHT")
            .arg(last["skipped_pct"].toDouble(), 0, 'f', 1));
    }
    if (result["network_tested"].toBool()) {
        const QJsonObject up = result["upload"].toObject();
        parts.append(QString::fromUtf8("Upload: %1 Mbps floor (%2 \xc2\xb7 %3 ms RTT)")
            .arg(up["p15_sustained_mbps"].toDouble(), 0, 'f', 1)
            .arg(up["stability_label"].toString())
            .arg(qRound(up["avg_rtt_ms"].toDouble())));
    } else if (latest_rec_["plan"].toObject()["apply_stream"].toBool(true) && bench_net_chk_->isChecked()) {
        parts.append("Upload test unavailable (offline/blocked) — used platform limits.");
    }
    bench_status_lbl_->setText(parts.join("   |   "));
    recompute_preview();
}

void AutoConfigDialog::on_apply()
{
    if (latest_rec_.isEmpty()) return;
    QString err;
    if (!ProfileApplier::apply_plan(latest_rec_["plan"].toObject(), err)) {
        QMessageBox::warning(this, "Could not apply settings", err);
        return;
    }
    current_ = HardwareProbe::probe_current_profile();
    update_backup_button();
    recompute_preview();
    QMessageBox::information(this, "Settings applied",
                             "Advanced Output settings are saved and loaded live in OBS!\n\n"
                             "A backup of your previous profile was saved — click 'Restore Previous Backup' anytime to undo.");
}

void AutoConfigDialog::on_restore()
{
    if (QMessageBox::question(this, "Restore backup",
                              "Restore your active OBS profile to the backup saved before Auto-Config Wizard last applied?") != QMessageBox::Yes) {
        return;
    }
    QString err;
    if (!ProfileApplier::restore_backup(err)) {
        QMessageBox::warning(this, "Could not restore backup", err);
        return;
    }
    current_ = HardwareProbe::probe_current_profile();
    sync_controls_from_profile();
    update_control_states();
    recompute_preview();
    QMessageBox::information(this, "Backup restored", "Your previous OBS profile settings have been restored.");
}
