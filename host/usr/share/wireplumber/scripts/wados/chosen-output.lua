-- An output the person chose though it isn't detected (Settings ▸ Sound ▸
-- Use anyway), kept across restarts.
--
-- A graphics driver may not pass on what a monitor says about its sound
-- (nouveau does this: the kernel's eld_valid stays 0), so every HDMI and
-- DisplayPort output counts as unplugged. WirePlumber then turns the card
-- off, and restores a saved choice only for an output that's detected. This
-- remembers the choice, and takes it only while the card has nothing that
-- is detected: a monitor or headphones found later win.

cutils = require ("common-utils")
log = Log.open_topic ("s-wados")

local state = State ("wados-chosen-output")
local chosen = state:load ()

local function profiles (device, id)
  local all = {}
  for p in device:iterate_params (id) do
    local profile = cutils.parseParam (p, id)
    if profile then
      table.insert (all, profile)
    end
  end
  return all
end

SimpleEventHook {
  name = "device/wados-remember-chosen-output",
  interests = {
    EventInterest {
      Constraint { "event.type", "=", "device-params-changed" },
      Constraint { "event.subject.param-id", "=", "Profile" },
    },
  },
  execute = function (event)
    local device = event:get_subject ()
    local name = device.properties ["device.name"]
    if not name then
      return
    end
    for _, profile in ipairs (profiles (device, "Profile")) do
      -- save: a person's doing, not WirePlumber's own choice.
      if profile.save and profile.name ~= "off" and chosen [name] ~= profile.name then
        chosen [name] = profile.name
        state:save_after_timeout (chosen)
      end
    end
  end
}:register ()

SimpleEventHook {
  name = "device/wados-find-chosen-output",
  after = { "device/find-stored-profile", "device/find-preferred-profile" },
  before = "device/find-best-profile",
  interests = {
    EventInterest {
      Constraint { "event.type", "=", "select-profile" },
    },
  },
  execute = function (event)
    if event:get_data ("selected-profile") then
      return
    end
    local device = event:get_subject ()
    local name = device.properties ["device.name"]
    local wanted = name and chosen [name]
    if not wanted then
      return
    end
    local found = nil
    for _, profile in ipairs (profiles (device, "EnumProfile")) do
      if profile.name == wanted then
        found = profile
      elseif profile.name ~= "off" and profile.name ~= "pro-audio" and profile.available ~= "no" then
        return
      end
    end
    if found then
      log:info (device, string.format ("'%s' isn't detected on '%s', but was chosen", wanted, name))
      event:set_data ("selected-profile", found)
    end
  end
}:register ()
