#include "AutoConfigDialog.hpp"

#include <obs.h>
#include <obs-frontend-api.h>
#include <obs-module.h>

#include <QAction>

OBS_DECLARE_MODULE()
OBS_MODULE_USE_DEFAULT_LOCALE("obs-autoconfig", "en-US")

MODULE_EXPORT const char *obs_module_description(void)
{
    return obs_module_text("PluginDescription");
}

namespace {

void open_wizard()
{
    auto *mw = static_cast<QWidget *>(obs_frontend_get_main_window());
    AutoConfigDialog dlg(mw);
    dlg.exec();
}

void on_frontend_event(obs_frontend_event event, void *)
{
    if (event == OBS_FRONTEND_EVENT_FINISHED_LOADING) {
        if (auto *act = static_cast<QAction *>(obs_frontend_add_tools_menu_qaction(obs_module_text("ToolsMenuItem")))) {
            QObject::connect(act, &QAction::triggered, open_wizard);
        }
    }
}

} // namespace

bool obs_module_load(void)
{
    obs_frontend_add_event_callback(on_frontend_event, nullptr);
    blog(LOG_INFO, "[obs-autoconfig] Loaded v1.0.2 (Plexus Forge)");
    return true;
}

void obs_module_unload(void)
{
    obs_frontend_remove_event_callback(on_frontend_event, nullptr);
    blog(LOG_INFO, "[obs-autoconfig] Unloaded.");
}
