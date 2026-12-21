#pragma once

#include <QJsonObject>
#include <QObject>
#include <QString>

#include <atomic>
#include <thread>

class BenchmarkRunner : public QObject {
    Q_OBJECT
public:
    explicit BenchmarkRunner(QObject *parent = nullptr);
    ~BenchmarkRunner() override;

    bool is_running() const { return running_.load(); }
    void start(const QJsonObject &config);
    void cancel();

signals:
    void progress_changed(int percent, const QString &stage);
    void finished(const QJsonObject &result);

private:
    void run_thread(QJsonObject config);
    QJsonObject bench_encoder(const QString &enc_id, const QString &preset_label,
                              const QJsonObject &sanitized_settings, int width, int height);
    QJsonObject bench_upload(int extra_outputs);

    std::atomic<bool> running_{false};
    std::atomic<bool> cancel_{false};
    std::thread worker_;
};
