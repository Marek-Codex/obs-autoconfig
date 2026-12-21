#pragma once

#include <QJsonObject>
#include <QString>

namespace ProfileApplier {

bool is_obs_output_busy();
QJsonObject backup_status_for_current_profile();
bool apply_plan(const QJsonObject &plan, QString &out_error);
bool restore_backup(QString &out_error);

} // namespace ProfileApplier
