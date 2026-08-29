--!strict

export type ProjectConfig = {
	projectRoot: string,
}

local ProjectSettings = {}
ProjectSettings.__index = ProjectSettings

local function trim(value: string): string
	return value:gsub("^%s+", ""):gsub("%s+$", "")
end

local function normalizeSlashes(value: string): string
	return value:gsub("\\", "/")
end

local function settingKey(): string
	local gameId = tostring(game.GameId)
	local placeId = tostring(game.PlaceId)
	if gameId == "0" and placeId == "0" then
		return "RefabProjectConfig:local:" .. game.Name
	end
	return "RefabProjectConfig:" .. gameId .. ":" .. placeId
end

function ProjectSettings.new(plugin: Plugin)
	return setmetatable({
		_plugin = plugin,
		_config = {
			projectRoot = "",
		} :: ProjectConfig,
	}, ProjectSettings)
end

function ProjectSettings:load(): ProjectConfig
	local saved = self._plugin:GetSetting(settingKey())
	if typeof(saved) == "table" then
		local root = saved.projectRoot
		if typeof(root) == "string" then
			self._config.projectRoot = normalizeSlashes(trim(root))
		end
	end

	return self:get()
end

function ProjectSettings:save(projectRoot: string, _unused: string?): ProjectConfig
	local root = normalizeSlashes(trim(projectRoot))

	self._config = {
		projectRoot = root,
	}

	self._plugin:SetSetting(settingKey(), self._config)
	return self:get()
end

function ProjectSettings:get(): ProjectConfig
	return {
		projectRoot = self._config.projectRoot,
	}
end

function ProjectSettings:resolveAssetPath(assetPath: string): string
	local config = self:get()
	local normalizedAssetPath = normalizeSlashes(assetPath):gsub("^/+", "")
	local projectAssetPath = normalizedAssetPath
	if config.projectRoot == "" then
		return projectAssetPath
	end

	return config.projectRoot:gsub("/+$", "") .. "/" .. projectAssetPath
end

function ProjectSettings:hasProjectRoot(): boolean
	return self._config.projectRoot ~= ""
end

return ProjectSettings
