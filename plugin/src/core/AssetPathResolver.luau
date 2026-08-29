--!strict

local Settings = require(script.Parent.Parent.config.Settings)
local AssetScope = require(script.Parent.AssetScope)

local AssetPathResolver = {}

local function sanitizeSegment(segment: string): string
	local cleaned = segment:gsub("[\\/:*?\"<>|]", "_")
	cleaned = cleaned:gsub("^%s+", ""):gsub("%s+$", "")
	if cleaned == "" then
		return "Unnamed"
	end
	return cleaned
end

local function stripExtension(name: string): string
	return (name:gsub("%.[rR][bB][xX][mM]$", ""):gsub("%.[rR][bB][xX][mM][xX]$", ""))
end

local function stripStoragePrefix(path: string): string
	local normalized = path:gsub("\\", "/")
	normalized = normalized:gsub("^places/[^/]+/content/", "")
	normalized = normalized:gsub("^places/[^/]+/", "")
	return normalized
end

function AssetPathResolver.getSupportedRoot(instance: Instance): Instance?
	local current: Instance? = instance
	while current and current ~= game do
		if AssetScope.isSupportedRootName(current.Name) and current.Parent == game then
			return current
		end
		current = current.Parent
	end
	return nil
end

local function collectManagedPathSegments(instance: Instance, root: Instance): (boolean, {string}?, string?)
	local segments = {}
	local current: Instance? = instance
	while current and current ~= root.Parent do
		if current ~= instance and current ~= root and current.ClassName ~= "Folder" then
			return false,
				nil,
				"Only Folder ancestors can become Refab paths. Select the parent asset instead, or move this asset under a Folder."
		end

		table.insert(segments, 1, current.Name)
		current = current.Parent
	end

	return true, segments, nil
end

function AssetPathResolver.instanceToAssetPath(instance: Instance): (boolean, string?, string?)
	local root = AssetPathResolver.getSupportedRoot(instance)
	if not root then
		return false, nil, "This asset is outside a supported root."
	end

	local ok, rawSegments, message = collectManagedPathSegments(instance, root)
	if not ok or not rawSegments then
		return false, nil, message
	end

	local segments = {}
	for _, segment in rawSegments do
		table.insert(segments, sanitizeSegment(segment))
	end
	local fileName = table.remove(segments)
	if not fileName then
		return false, nil, "Unable to resolve this asset path."
	end

	local parentPath = table.concat(segments, "/")
	local assetPath = parentPath .. "/" .. fileName .. ".rbxm"
	return true, assetPath, parentPath
end

function AssetPathResolver.instanceToTargetPath(instance: Instance): (boolean, string?, string?)
	local root = AssetPathResolver.getSupportedRoot(instance)
	if not root then
		return false, nil, "This asset is outside a supported root."
	end

	local ok, segments, message = collectManagedPathSegments(instance, root)
	if not ok or not segments then
		return false, nil, message
	end

	return true, table.concat(segments, "."), nil
end

function AssetPathResolver.fileNameToAssetPath(fileName: string): string
	local normalized = fileName:gsub("\\", "/")
	normalized = normalized:gsub("^/+", "")
	normalized = normalized:gsub("^content/", "")
	normalized = normalized:gsub("^places/[^/]+/content/", "")
	normalized = normalized:gsub("^places/[^/]+/", "")
	if not normalized:match("%.rbxm$") and not normalized:match("%.rbxmx$") then
		normalized ..= ".rbxm"
	end

	return normalized
end

function AssetPathResolver.assetPathToParent(assetPath: string): (boolean, Instance?, string?)
	local normalized = stripStoragePrefix(assetPath)

	local parts = {}
	for part in normalized:gmatch("[^/]+") do
		table.insert(parts, part)
	end

	if #parts < 2 then
		return false, nil, "Asset path must include a supported root and file name."
	end

	local rootName = parts[1]
	if not AssetScope.isSupportedRootName(rootName) then
		return false, nil, "Unsupported asset root: " .. rootName
	end

	local parent: Instance? = game:FindFirstChild(rootName)
	if not parent then
		return false, nil, "Roblox service not found: " .. rootName
	end

	for index = 2, #parts - 1 do
		local folderName = stripExtension(parts[index])
		local child = parent:FindFirstChild(folderName)
		if not child then
			child = Instance.new("Folder")
			child.Name = folderName
			child.Parent = parent
		end
		parent = child
	end

	return true, parent, nil
end

function AssetPathResolver.assetPathToName(assetPath: string): (boolean, string?, string?)
	local normalized = stripStoragePrefix(assetPath)
	local fileName = normalized:match("([^/]+)$")
	if not fileName then
		return false, nil, "Asset path must include a file name."
	end

	return true, stripExtension(fileName), nil
end

function AssetPathResolver.fileNameToParentPath(fileName: string): string
	local assetPath = AssetPathResolver.fileNameToAssetPath(fileName)
	local normalized = stripStoragePrefix(assetPath)
	local fileOnly = normalized:match("([^/]+)$") or normalized
	if fileOnly == normalized then
		return ""
	end
	return normalized:sub(1, #normalized - #fileOnly - 1)
end

return AssetPathResolver
