--!strict

local HttpService = game:GetService("HttpService")

local Settings = require(script.Parent.Parent.config.Settings)

local AssetRegistry = {}
local METADATA_VERSION = 2

export type Metadata = {
	v: number?,
	id: string?,
	path: string?,
	hash: string?,
}

local function slugify(value: string): string
	local slug = value:lower()
	slug = slug:gsub("[^%w]+", "_")
	slug = slug:gsub("^_+", ""):gsub("_+$", "")
	if slug == "" then
		return "asset"
	end
	return slug
end

local function readStringAttribute(instance: Instance, attributeName: string?): string?
	if typeof(attributeName) ~= "string" or attributeName == "" then
		return nil
	end

	local value = instance:GetAttribute(attributeName)
	if typeof(value) == "string" and value ~= "" then
		return value
	end

	return nil
end

local function normalizeMetadata(value: any): Metadata
	local metadata: Metadata = {}
	if typeof(value) ~= "table" then
		return metadata
	end

	if typeof(value.v) == "number" then
		metadata.v = value.v
	end
	if typeof(value.id) == "string" and value.id ~= "" then
		metadata.id = value.id
	end
	if typeof(value.path) == "string" and value.path ~= "" then
		metadata.path = value.path
	end
	if typeof(value.hash) == "string" and value.hash ~= "" then
		metadata.hash = value.hash
	end

	return metadata
end

local function readLegacyMetadata(instance: Instance): Metadata
	local legacy = Settings.LegacyAttributes
	return normalizeMetadata({
		v = 1,
		id = readStringAttribute(instance, legacy.AssetId),
		path = readStringAttribute(instance, legacy.SourcePath),
		hash = readStringAttribute(instance, legacy.LocalHash),
	})
end

local function clearLegacyAttributes(instance: Instance)
	local legacy = Settings.LegacyAttributes
	instance:SetAttribute(legacy.AssetId, nil)
	instance:SetAttribute(legacy.SourcePath, nil)
	instance:SetAttribute(legacy.TargetPath, nil)
	instance:SetAttribute(legacy.LocalHash, nil)
	instance:SetAttribute(legacy.Version, nil)
end

local function captureAttributes(instance: Instance, names: {string}): {[string]: any}
	local values = {}
	for _, name in names do
		values[name] = instance:GetAttribute(name)
	end
	return values
end

local function restoreAttributes(instance: Instance, values: {[string]: any})
	for name, value in values do
		instance:SetAttribute(name, value)
	end
end

function AssetRegistry.getMetadata(instance: Instance): Metadata
	local rawMetadata = readStringAttribute(instance, Settings.Attributes.Metadata)
	if rawMetadata then
		local decodeOk, decoded = pcall(function()
			return HttpService:JSONDecode(rawMetadata)
		end)

		if decodeOk then
			local metadata = normalizeMetadata(decoded)
			if metadata.id then
				return metadata
			end
		end
	end

	return readLegacyMetadata(instance)
end

function AssetRegistry.setMetadata(instance: Instance, metadata: Metadata)
	local normalized = normalizeMetadata(metadata)
	normalized.v = METADATA_VERSION

	instance:SetAttribute(Settings.Attributes.Metadata, HttpService:JSONEncode(normalized))
	clearLegacyAttributes(instance)
end

function AssetRegistry.withSerializableMetadata(instance: Instance, sourcePath: string, callback: () -> any): (boolean, any)
	local legacy = Settings.LegacyAttributes
	local saved = captureAttributes(instance, {
		Settings.Attributes.Metadata,
		legacy.AssetId,
		legacy.SourcePath,
		legacy.TargetPath,
		legacy.LocalHash,
		legacy.Version,
	})

	local metadata = AssetRegistry.getMetadata(instance)
	if metadata.id then
		AssetRegistry.setMetadata(instance, {
			v = METADATA_VERSION,
			id = metadata.id,
			path = sourcePath,
			hash = nil,
		})
	end

	local ok, result = pcall(callback)
	restoreAttributes(instance, saved)
	return ok, result
end

function AssetRegistry.getAssetId(instance: Instance): string?
	return AssetRegistry.getMetadata(instance).id
end

function AssetRegistry.isManaged(instance: Instance): boolean
	return AssetRegistry.getAssetId(instance) ~= nil
end

function AssetRegistry.ensureAssetId(instance: Instance): string
	local metadata = AssetRegistry.getMetadata(instance)
	if metadata.id then
		return metadata.id
	end

	metadata.id = slugify(instance.Name) .. "_" .. HttpService:GenerateGUID(false):sub(1, 8)
	AssetRegistry.setMetadata(instance, metadata)
	return metadata.id
end

function AssetRegistry.register(instance: Instance, sourcePath: string, localHash: string?): string
	local metadata = AssetRegistry.getMetadata(instance)
	metadata.id = metadata.id or AssetRegistry.ensureAssetId(instance)
	metadata.path = sourcePath
	metadata.hash = if localHash and localHash ~= "" then localHash else nil
	AssetRegistry.setMetadata(instance, metadata)
	return metadata.id :: string
end

function AssetRegistry.registerWithId(instance: Instance, assetId: string, sourcePath: string, localHash: string?): string
	local metadata = AssetRegistry.getMetadata(instance)
	metadata.id = if assetId ~= "" then assetId else metadata.id
	metadata.id = metadata.id or AssetRegistry.ensureAssetId(instance)
	metadata.path = sourcePath
	metadata.hash = if localHash and localHash ~= "" then localHash else nil
	AssetRegistry.setMetadata(instance, metadata)
	return metadata.id :: string
end

function AssetRegistry.getSourcePath(instance: Instance): string?
	return AssetRegistry.getMetadata(instance).path
end

function AssetRegistry.getLocalHash(instance: Instance): string?
	return AssetRegistry.getMetadata(instance).hash
end

function AssetRegistry.hasAppliedHash(instance: Instance, localHash: string?): boolean
	if not localHash or localHash == "" then
		return false
	end
	return AssetRegistry.getLocalHash(instance) == localHash
end

function AssetRegistry.hasAppliedLocalHash(instance: Instance, sourcePath: string, localHash: string?): boolean
	return AssetRegistry.getSourcePath(instance) == sourcePath and AssetRegistry.hasAppliedHash(instance, localHash)
end

return AssetRegistry
