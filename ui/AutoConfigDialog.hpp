#pragma once

#include <QCheckBox>
#include <QComboBox>
#include <QDialog>
#include <QGroupBox>
#include <QJsonObject>
#include <QLabel>
#include <QProgressBar>
#include <QPushButton>
#include <QSpinBox>
#include <QTableWidget>

class BenchmarkRunner;

class AutoConfigDialog : public QDialog {
    Q_OBJECT
public:
    explicit AutoConfigDialog(QWidget *parent = nullptr);
    ~AutoConfigDialog() override;

private:
    void build_ui();
    void refresh_probe_and_header();
    void sync_controls_from_profile();
    void update_control_states();
    void populate_override_combos();
    void recompute_preview();
    void update_backup_button();
    void set_group_expanded(QGroupBox *grp, QWidget *content, bool expanded);
    void on_run_benchmark();
    void on_benchmark_finished(const QJsonObject &result);
    void on_apply();
    void on_restore();

    QJsonObject system_;
    QJsonObject current_;
    QJsonObject benchmark_;
    QJsonObject latest_rec_;
    BenchmarkRunner *runner_ = nullptr;

    // Header
    QLabel *hw_gpu_lbl_ = nullptr;
    QLabel *hw_cpu_lbl_ = nullptr;
    QLabel *hw_dest_pill_ = nullptr;
    QLabel *hw_ms_pill_ = nullptr;

    // Intent controls
    QComboBox *style_combo_ = nullptr;
    QComboBox *target_combo_ = nullptr;
    QComboBox *rec_mode_combo_ = nullptr;
    QCheckBox *ignore_caps_chk_ = nullptr;
    QCheckBox *vod_chk_ = nullptr;
    QComboBox *vod_track_combo_ = nullptr;
    QCheckBox *ms_compat_chk_ = nullptr;

    // Benchmark bar
    QPushButton *bench_btn_ = nullptr;
    QCheckBox *bench_net_chk_ = nullptr;
    QSpinBox *manual_upload_spin_ = nullptr;
    QProgressBar *bench_bar_ = nullptr;
    QLabel *bench_status_lbl_ = nullptr;

    // Collapsible fine-tune overrides
    QGroupBox *ovr_group_ = nullptr;
    QWidget *ovr_content_ = nullptr;
    QComboBox *ovr_stream_enc_ = nullptr;
    QComboBox *ovr_res_ = nullptr;
    QComboBox *ovr_fps_ = nullptr;
    QSpinBox *ovr_bitrate_ = nullptr;
    QComboBox *ovr_audio_br_ = nullptr;
    QComboBox *ovr_stream_track_ = nullptr;
    QComboBox *ovr_rec_enc_ = nullptr;
    QSpinBox *ovr_rec_cqp_ = nullptr;
    QComboBox *ovr_rec_tracks_ = nullptr;
    QComboBox *ovr_rec_format_ = nullptr;

    // Preview card
    QLabel *quality_pill_ = nullptr;
    QLabel *summary_lbl_ = nullptr;
    QLabel *reasons_lbl_ = nullptr;
    QTableWidget *diff_table_ = nullptr;

    // Footer
    QPushButton *restore_btn_ = nullptr;
    QPushButton *apply_btn_ = nullptr;
};
