--!strict

local ChangeHistoryService = game:GetService("ChangeHistoryService")
local SerializationService = game:GetService("SerializationService")

local AssetPathResolver = require(script.Parent.Parent.core.AssetPathResolver)
local AssetRegistry = require(script.Parent.Parent.core.AssetRegistry)
local Base64 = require(script.Parent.Parent.core.Base64)
local AssetDefinition = require(script.Parent.Parent.core.AssetDefinition)
local Settings = require(script.Parent.Parent.config.Settings)
local AssetScope = require(script.Parent.Parent.core.AssetScope)

export type ImportResult = {
	ok: boolean,
	message: string,
	count: number,
}

local ImportService = {}
ImportService.__index = ImportService

function ImportService.new(helperClient: any)
	return setmetatable({
		_helperClient = helperClient,
	}, ImportService)
end

local function helperStatusToAssetStatus(status: string?): AssetDefinition.AssetStatus
	if status == "new" then
		return "New"
	elseif status == "changed" then
		return "Changed"
	end
	return "Ready"
end

local function stripExtension(name: string): string
	return (name:gsub("%.[rR][bB][xX][mM]$", ""):gsub("%.[rR][bB][xX][mM][xX]$", ""))
end

local function splitAssetPath(assetPath: string): {string}
	local normalized = assetPath:gsub("\\", "/")
	normalized = normalized:gsub("^places/[^/]+/content/", "")
	normalized = normalized:gsub("^places/[^/]+/", "")
	local parts = {}
	for part in normalized:gmatch("[^/]+") do
		table.insert(parts, part)
	end
	return parts
end

local function findExistingTarget(assetPath: string): Instance?
	local parts = splitAssetPath(assetPath)
	if #parts < 2 then
		return nil
	end

	local current: Instance? = game:FindFirstChild(parts[1])
	if not current then
		return nil
	end

	for index = 2, #parts - 1 do
		current = current:FindFirstChild(stripExtension(parts[index]))
		if not current then
			return nil
		end
	end

	return current:FindFirstChild(stripExtension(parts[#parts]))
end

local function findManagedInstanceByAssetId(assetId: string): Instance?
	if assetId == "" then
		return nil
	end

	for _, rootName in AssetScope.getSupportedRootNames() do
		local root = game:FindFirstChild(rootName)
		if not root then
			continue
		end

		for _, instance in root:GetDescendants() do
			if AssetRegistry.getAssetId(instance) == assetId then
				return instance
			end
		end
	end

	return nil
end

local function normalizeSource(source: string): string
	return AssetPathResolver.fileNameToAssetPath(source)
end

local function collectManagedInstances(): {Instance}
	local instances = {}
	for _, rootName in AssetScope.getSupportedRootNames() do
		local root = game:FindFirstChild(rootName)
		if not root then
			continue
		end

		for _, instance in root:GetDescendants() do
			if AssetRegistry.isManaged(instance) then
				table.insert(instances, instance)
			end
		end
	end
	return instances
end

local function isMetadataAssetId(assetId: string?, source: string): boolean
	return typeof(assetId) == "string" and assetId ~= "" and assetId ~= source
end

local function readLocalAssetId(helperClient: any, source: string): string?
	local readOk, dataBase64 = helperClient:readAsset(source)
	if not readOk or not dataBase64 then
		return nil
	end

	local binary = Base64.decode(dataBase64)
	local serialized = buffer.fromstring(binary)
	local deserializeOk, deserializedOrError = pcall(function()
		return SerializationService:DeserializeInstancesAsync(serialized)
	end)

	if not deserializeOk or typeof(deserializedOrError) ~= "table" then
		return nil
	end

	local assetId: string? = nil
	for _, instance in deserializedOrError :: {Instance} do
		if not assetId then
			assetId = AssetRegistry.getAssetId(instance)
		end
		instance:Destroy()
	end

	return assetId
end

local function beginRecording(): any?
	local ok, recording = pcall(function()
		return ChangeHistoryService:TryBeginRecording("Refab Apply", "Apply Refab assets")
	end)
	if ok then
		return recording
	end
	return nil
end

local function finishRecording(recording: any?, operation: Enum.FinishRecordingOperation)
	if not recording then
		return
	end

	pcall(function()
		ChangeHistoryService:FinishRecording(recording, operation)
	end)
end

local function fail(recording: any?, message: string, imported: number): ImportResult
	finishRecording(recording, Enum.FinishRecordingOperation.Cancel)
	return {
		ok = false,
		message = message,
		count = imported,
	}
end

local function appendFailure(failures: {string}, assetPath: string, message: string)
	table.insert(failures, assetPath .. ": " .. message)
end

local function summarizeFailures(failures: {string}, imported: number): string
	local preview = {}
	for index, message in failures do
		if index > 3 then
			table.insert(preview, "and " .. tostring(#failures - 3) .. " more")
			break
		end
		table.insert(preview, message)
	end

	local prefix = if imported > 0
		then "Applied " .. tostring(imported) .. " asset(s), but some assets could not be applied."
		else "No assets were applied."

	return prefix .. "\n\n" .. table.concat(preview, "\n")
end

local function compareLocalAssetToRoblox(helperClient: any, source: string, localHash: string?, existingTarget: Instance?): (AssetDefinition.AssetStatus, string?)
	if not existingTarget then
		return "New", nil
	end

	if AssetRegistry.hasAppliedLocalHash(existingTarget, source, localHash) then
		return "Ready", "sha256 " .. string.sub(localHash :: string, 1, 12)
	end

	local serializeOk, serializedOrError = AssetRegistry.withSerializableMetadata(existingTarget, source, function()
		return SerializationService:SerializeInstancesAsync({ existingTarget })
	end)
	if not serializeOk or typeof(serializedOrError) ~= "buffer" then
		return "Warning", "Unable to compare existing Roblox instance."
	end

	local compare = helperClient:compareAsset({
		source = source,
		dataBase64 = Base64.encode(buffer.tostring(serializedOrError :: buffer)),
	})
	if not compare.ok then
		return "Warning", compare.message or "Unable to compare with local library."
	end

	local status = helperStatusToAssetStatus(compare.status)
	if status == "Ready" then
		return "Ready", if compare.hash then "sha256 " .. string.sub(compare.hash, 1, 12) else nil
	end

	return status, if compare.hash then "sha256 " .. string.sub(compare.hash, 1, 12) else nil
end

function ImportService:listHelperAssets(): ({AssetDefinition.AssetDefinition}, string?)
	local ok, helperAssets, message = self._helperClient:listAssets()
	if not ok then
		return {}, message
	end

	local assets = {}
	local localSources: {[string]: boolean} = {}
	local localAssetIds: {[string]: boolean} = {}
	for _, helperAsset in helperAssets do
		local source = helperAsset.source
		localSources[normalizeSource(source)] = true
		local helperAssetId = helperAsset.id
		if isMetadataAssetId(helperAssetId, source) then
			localAssetIds[helperAssetId :: string] = true
		end
		local parentPath = AssetPathResolver.fileNameToParentPath(source)

		if not AssetScope.isAssetPathInSupportedRoot(source) then
			table.insert(assets, {
				id = source,
				name = helperAsset.name,
				className = helperAsset.className or "rbxm",
				instance = nil,
				assetPath = source,
				fullAssetPath = source,
				parentPath = parentPath,
				assetId = source,
				managed = false,
				selected = false,
				status = "Error",
				message = "Unsupported asset root. Put the file under one of: " .. AssetScope.formatSupportedRoots() .. ".",
				sourceFile = nil,
			})
			continue
		end

		local existingTarget = findExistingTarget(source)
		local moveMessage: string? = nil
		if not existingTarget then
			local localAssetId = if isMetadataAssetId(helperAsset.id, source)
				then helperAsset.id
				else readLocalAssetId(self._helperClient, source)
			if localAssetId then
				existingTarget = findManagedInstanceByAssetId(localAssetId)
				if existingTarget then
					moveMessage = "Moved from " .. (AssetRegistry.getSourcePath(existingTarget) or existingTarget:GetFullName())
				end
			end
		end
		local status, compareMessage = compareLocalAssetToRoblox(self._helperClient, source, helperAsset.hash, existingTarget)
		if moveMessage then
			status = "Moved"
			compareMessage = moveMessage
		end
		if status == "Ready" then
			continue
		end

		local asset = {
			id = source,
			name = helperAsset.name,
			className = helperAsset.className or "rbxm",
			instance = nil,
			assetPath = source,
			fullAssetPath = source,
			parentPath = parentPath,
			assetId = source,
			managed = status ~= "New",
			selected = true,
			status = status,
			message = compareMessage or (if helperAsset.hash then "local sha256 " .. string.sub(helperAsset.hash, 1, 12) else nil),
			sourceFile = nil,
		}
		table.insert(assets, asset)
	end

	for _, instance in collectManagedInstances() do
		local sourcePath = AssetRegistry.getSourcePath(instance)
		if not sourcePath then
			continue
		end

		if localSources[normalizeSource(sourcePath)] then
			continue
		end
		local assetId = AssetRegistry.getAssetId(instance)
		if assetId and localAssetIds[assetId] then
			continue
		end

		local parentPath = AssetPathResolver.fileNameToParentPath(sourcePath)
		table.insert(assets, {
			id = instance:GetDebugId(0),
			name = instance.Name,
			className = instance.ClassName,
			instance = instance,
			assetPath = sourcePath,
			fullAssetPath = sourcePath,
			parentPath = parentPath,
			assetId = assetId,
			managed = true,
			selected = true,
			status = "Deleted",
			message = "Local file was deleted.",
			sourceFile = nil,
		})
	end

	if #assets == 0 and #helperAssets > 0 then
		return assets, "No local changes to apply."
	end

	return assets, nil
end

function ImportService:importSelectedFromHelper(assets: {AssetDefinition.AssetDefinition}): ImportResult
	local selectedAssets = {}
	for _, asset in assets do
		if asset.selected and asset.status ~= "Error" then
			table.insert(selectedAssets, asset)
		end
	end

	if #selectedAssets == 0 then
		return {
			ok = false,
			message = "No library assets staged.",
			count = 0,
		}
	end

	local recording = beginRecording()
	local imported = 0
	local failures = {}

	for _, asset in selectedAssets do
		if asset.status == "Deleted" then
			if asset.instance and asset.instance.Parent then
				asset.instance:Destroy()
				imported += 1
			else
				appendFailure(failures, asset.assetPath, "Matching Roblox Instance was not found.")
			end
			continue
		end

		local readOk, dataBase64, helperAsset, readMessage = self._helperClient:readAsset(asset.assetPath)
		if not readOk or not dataBase64 then
			appendFailure(failures, asset.assetPath, readMessage or "Failed to read file from Refab CLI.")
			continue
		end

		local binary = Base64.decode(dataBase64)
		local serialized = buffer.fromstring(binary)
		local deserializeOk, deserializedOrError = pcall(function()
			return SerializationService:DeserializeInstancesAsync(serialized)
		end)

		if not deserializeOk or typeof(deserializedOrError) ~= "table" then
			appendFailure(failures, asset.assetPath, "Failed to deserialize: " .. tostring(deserializedOrError))
			continue
		end

		local okParent, parent, parentMessage = AssetPathResolver.assetPathToParent(asset.assetPath)
		if not okParent or not parent then
			appendFailure(failures, asset.assetPath, parentMessage or "Failed to resolve parent.")
			continue
		end

		local okName, targetName, nameMessage = AssetPathResolver.assetPathToName(asset.assetPath)
		if not okName or not targetName then
			appendFailure(failures, asset.assetPath, nameMessage or "Failed to resolve asset name.")
			continue
		end

		local deserialized = deserializedOrError :: {Instance}
		if #deserialized == 0 then
			appendFailure(failures, asset.assetPath, "No Instances were found inside this file.")
			continue
		end

		local targetInstance: Instance
		if #deserialized == 1 then
			targetInstance = deserialized[1]
			targetInstance.Name = targetName
		else
			local folder = Instance.new("Folder")
			folder.Name = targetName
			for _, instance in deserialized do
				instance.Parent = folder
			end
			targetInstance = folder
		end

		local applyOk, applyError = pcall(function()
			local existing = parent:FindFirstChild(targetName)
			if existing then
				existing:Destroy()
			end
			local incomingAssetId = AssetRegistry.getAssetId(targetInstance)
			local metadataAssetId = if helperAsset and isMetadataAssetId(helperAsset.id, asset.assetPath)
				then helperAsset.id
				else incomingAssetId
			if metadataAssetId then
				local movedExisting = findManagedInstanceByAssetId(metadataAssetId)
				if movedExisting and movedExisting.Parent then
					movedExisting:Destroy()
				end
			end
			targetInstance.Parent = parent
			if helperAsset then
				if metadataAssetId then
					AssetRegistry.registerWithId(targetInstance, metadataAssetId, asset.assetPath, helperAsset.hash)
				else
					AssetRegistry.register(targetInstance, asset.assetPath, helperAsset.hash)
				end
			end
		end)

		if not applyOk then
			appendFailure(failures, asset.assetPath, "Failed to apply: " .. tostring(applyError))
			continue
		end

		if helperAsset then
			local appliedAssetId = AssetRegistry.getAssetId(targetInstance)
			if appliedAssetId then
				local metadataResult = self._helperClient:writeMetadata({
					source = asset.assetPath,
					id = appliedAssetId,
					className = targetInstance.ClassName,
				})
				if not metadataResult.ok then
					appendFailure(failures, asset.assetPath, "Applied asset but failed to update local metadata: " .. tostring(metadataResult.message))
					continue
				end
			end
		end

		imported += 1
	end

	if imported > 0 then
		finishRecording(recording, Enum.FinishRecordingOperation.Commit)
	else
		finishRecording(recording, Enum.FinishRecordingOperation.Cancel)
	end

	if #failures > 0 then
		return {
			ok = false,
			message = summarizeFailures(failures, imported),
			count = imported,
		}
	end

	return {
		ok = true,
		message = "Applied " .. tostring(imported) .. " local asset(s) to the place.",
		count = imported,
	}
end

return ImportService
