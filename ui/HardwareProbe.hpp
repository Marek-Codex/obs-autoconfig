#pragma once

#include <QJsonObject>
#include <QString>

namespace HardwareProbe {

QJsonObject probe_system_snapshot();
QJsonObject probe_current_profile();
QJsonObject sanitize_encoder_json(const QString &encoder_id, const QJsonObject &desired);
QString read_text_file(const QString &path, bool *exists_out = nullptr);

} // namespace HardwareProbe
