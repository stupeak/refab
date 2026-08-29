--!strict

local ExportView = require(script.Parent.ExportView)
local ImportView = require(script.Parent.ImportView)
local Button = require(script.Parent.components.Button)
local Settings = require(script.Parent.Parent.config.Settings)

local MainWindow = {}
MainWindow.__index = MainWindow

export type MainWindow = typeof(setmetatable({} :: {
	_plugin: Plugin,
	_widget: DockWidgetPluginGui,
	_exportView: ExportView.Handle?,
	_importView: ImportView.Handle?,
	_content: Frame,
	_tabs: Frame,
	_statePanel: Frame,
	_stateTitle: TextLabel,
	_stateBody: TextLabel,
	_stateActions: Frame,
	_stateCancelButton: TextButton,
	_stateConfirmButton: TextButton,
	_exportTab: TextButton,
	_importTab: TextButton,
	_helperState: TextLabel,
	_helperProject: TextLabel,
	_placeLabel: TextLabel,
	_placeButton: TextButton,
	_placeMenu: Frame,
	_connectButton: TextButton,
	_connected: boolean,
	_places: {any},
	_selectedPlaceName: string?,
	_confirmedPlaceMismatches: {[string]: boolean},
	_refreshHelper: (() -> ())?,
	_mode: "Export" | "Import",
}, MainWindow))

local function createCountBadge(name: string, color: Color3): TextLabel
	local badge = Instance.new("TextLabel")
	badge.Name = name
	badge.Size = UDim2.new(0, 18, 0, 16)
	badge.BackgroundColor3 = color
	badge.BorderSizePixel = 0
	badge.Text = "0"
	badge.TextColor3 = Color3.fromRGB(255, 255, 255)
	badge.TextSize = 11
	badge.Font = Enum.Font.SourceSansBold
	badge.Visible = false
	badge.Parent = nil
	badge.AutomaticSize = Enum.AutomaticSize.X

	local padding = Instance.new("UIPadding")
	padding.PaddingLeft = UDim.new(0, 6)
	padding.PaddingRight = UDim.new(0, 6)
	padding.Parent = badge

	local corner = Instance.new("UICorner")
	corner.CornerRadius = UDim.new(0, 8)
	corner.Parent = badge

	return badge
end

local function createTab(text: string): TextButton
	local tab = Button.create({ text = "", height = 28 })
	tab.Size = UDim2.new(0.5, -3, 0, 28)
	tab.BackgroundColor3 = Color3.fromRGB(222, 222, 222)
	tab.BorderColor3 = Color3.fromRGB(150, 150, 150)
	tab.Text = ""

	local corner = Instance.new("UICorner")
	corner.CornerRadius = UDim.new(0, 8)
	corner.Parent = tab

	local tabLabel = Instance.new("TextLabel")
	tabLabel.Name = "TabLabel"
	tabLabel.Position = UDim2.new(0, 10, 0, 0)
	tabLabel.Size = UDim2.new(1, -76, 1, 0)
	tabLabel.BackgroundTransparency = 1
	tabLabel.Text = text
	tabLabel.TextXAlignment = Enum.TextXAlignment.Left
	tabLabel.TextYAlignment = Enum.TextYAlignment.Center
	tabLabel.TextColor3 = Color3.fromRGB(35, 35, 35)
	tabLabel.TextSize = 14
	tabLabel.Font = Enum.Font.SourceSansSemibold
	tabLabel.TextTruncate = Enum.TextTruncate.AtEnd
	tabLabel.Parent = tab

	local badgeGroup = Instance.new("Frame")
	badgeGroup.Name = "BadgeGroup"
	badgeGroup.AnchorPoint = Vector2.new(1, 0.5)
	badgeGroup.Position = UDim2.new(1, -8, 0.5, 0)
	badgeGroup.Size = UDim2.new(0, 0, 0, 16)
	badgeGroup.AutomaticSize = Enum.AutomaticSize.X
	badgeGroup.BackgroundTransparency = 1
	badgeGroup.Parent = tab

	local badgeLayout = Instance.new("UIListLayout")
	badgeLayout.FillDirection = Enum.FillDirection.Horizontal
	badgeLayout.HorizontalAlignment = Enum.HorizontalAlignment.Right
	badgeLayout.VerticalAlignment = Enum.VerticalAlignment.Center
	badgeLayout.Padding = UDim.new(0, 4)
	badgeLayout.SortOrder = Enum.SortOrder.LayoutOrder
	badgeLayout.Parent = badgeGroup

	local newBadge = createCountBadge("NewCountBadge", Color3.fromRGB(36, 132, 82))
	newBadge.LayoutOrder = 1
	newBadge.Parent = badgeGroup

	local changedBadge = createCountBadge("ChangedCountBadge", Color3.fromRGB(180, 128, 24))
	changedBadge.LayoutOrder = 2
	changedBadge.Parent = badgeGroup

	return tab
end

local function setTabCounts(tab: TextButton, newCount: number, changedCount: number)
	local badgeGroup = tab:FindFirstChild("BadgeGroup")
	local newBadge = if badgeGroup then badgeGroup:FindFirstChild("NewCountBadge") else nil
	if newBadge and newBadge:IsA("TextLabel") then
		newBadge.Text = tostring(newCount)
		newBadge.Visible = newCount > 0
	end

	local changedBadge = if badgeGroup then badgeGroup:FindFirstChild("ChangedCountBadge") else nil
	if changedBadge and changedBadge:IsA("TextLabel") then
		changedBadge.Text = tostring(changedCount)
		changedBadge.Visible = changedCount > 0
	end

	local visibleBadgeCount = 0
	if newCount > 0 then
		visibleBadgeCount += 1
	end
	if changedCount > 0 then
		visibleBadgeCount += 1
	end

	local digitCount = math.max(#tostring(newCount), #tostring(changedCount))
	local estimatedBadgeWidth = if visibleBadgeCount == 0 then 0 else math.max(18, 12 + digitCount * 7)
	local reservedWidth = visibleBadgeCount * estimatedBadgeWidth + math.max(visibleBadgeCount - 1, 0) * 4 + 20
	local label = tab:FindFirstChild("TabLabel")
	if label and label:IsA("TextLabel") then
		label.Size = UDim2.new(1, -math.max(40, reservedWidth), 1, 0)
	end
end

local function setTabSelected(tab: TextButton, selected: boolean)
	tab.BackgroundColor3 = if selected then Color3.fromRGB(40, 105, 170) else Color3.fromRGB(232, 232, 232)
	tab.BorderColor3 = if selected then Color3.fromRGB(28, 82, 138) else Color3.fromRGB(178, 178, 178)
	tab.BorderSizePixel = if selected then 2 else 1
	tab.Font = if selected then Enum.Font.SourceSansBold else Enum.Font.SourceSansSemibold
	local label = tab:FindFirstChild("TabLabel")
	if label and label:IsA("TextLabel") then
		label.TextColor3 = if selected then Color3.fromRGB(255, 255, 255) else Color3.fromRGB(35, 35, 35)
		label.Font = if selected then Enum.Font.SourceSansBold else Enum.Font.SourceSansSemibold
	end

end

local function createLabel(text: string, size: number?, bold: boolean?): TextLabel
	local label = Instance.new("TextLabel")
	label.BackgroundTransparency = 1
	label.Text = text
	label.TextXAlignment = Enum.TextXAlignment.Left
	label.TextYAlignment = Enum.TextYAlignment.Center
	label.TextColor3 = Color3.fromRGB(65, 65, 65)
	label.TextSize = size or 13
	label.Font = if bold then Enum.Font.SourceSansSemibold else Enum.Font.SourceSans
	label.TextTruncate = Enum.TextTruncate.AtEnd
	return label
end

local function normalizePlaceName(value: string): string
	return string.lower(value:gsub("%s+", ""):gsub("[^%w_%-]", ""))
end

local function chooseDefaultPlace(places: {any}?): string?
	if typeof(places) ~= "table" or #places == 0 then
		return nil
	end

	local placeId = game.PlaceId
	if placeId ~= 0 then
		for _, place in places do
			if tonumber(place.placeId) == placeId then
				return place.name
			end
		end
	end

	local gameName = normalizePlaceName(game.Name)
	for _, place in places do
		if normalizePlaceName(tostring(place.name or "")) == gameName then
			return place.name
		end
	end

	if #places == 1 then
		return places[1].name
	end

	return nil
end

local function findPlaceIndex(places: {any}, placeName: string?): number
	for index, place in places do
		if place.name == placeName then
			return index
		end
	end
	return 0
end

local function findPlaceByName(places: {any}, placeName: string?): any?
	for _, place in places do
		if place.name == placeName then
			return place
		end
	end
	return nil
end

local function placeIdMismatch(place: any?): string?
	if not place or game.PlaceId == 0 then
		return nil
	end

	local configuredPlaceId = tonumber(place.placeId)
	if configuredPlaceId and configuredPlaceId ~= game.PlaceId then
		return "This Studio place is " .. tostring(game.PlaceId)
			.. ", but "
			.. tostring(place.name)
			.. " is bound to "
			.. tostring(configuredPlaceId)
			.. " in refab.toml. You may be connected to the wrong place."
	end

	return nil
end

local function metadataIssueMessage(metadata: any?): string?
	if typeof(metadata) ~= "table" then
		return nil
	end
	if metadata.ok == true then
		return nil
	end

	local missing = tonumber(metadata.missing) or 0
	local orphan = tonumber(metadata.orphan) or 0
	local invalid = tonumber(metadata.invalid) or 0
	local changed = tonumber(metadata.changed) or 0
	local total = missing + orphan + invalid + changed
	if total == 0 then
		return nil
	end

	return "Local metadata needs repair. Run refab repair."
end

local function addCorner(parent: GuiObject, radius: number)
	local corner = Instance.new("UICorner")
	corner.CornerRadius = UDim.new(0, radius)
	corner.Parent = parent
end

local function addStroke(parent: GuiObject, color: Color3, thickness: number?)
	local stroke = Instance.new("UIStroke")
	stroke.ApplyStrokeMode = Enum.ApplyStrokeMode.Border
	stroke.Color = color
	stroke.Thickness = thickness or 1
	stroke.Parent = parent
	return stroke
end

local function formatConnectIssue(rawMessage: string?): string
	local details = tostring(rawMessage or "")
	local lowerDetails = string.lower(details)

	local reason = "Refab could not connect to the local CLI."
	local action = "Run `refab run` from your Roblox project root, then click Connect again."

	if string.find(lowerDetails, "http requests") or string.find(lowerDetails, "httprequests") then
		reason = "Roblox Studio is blocking local HTTP requests."
		action = "Enable HTTP Requests in Game Settings, then try Connect again."
	elseif string.find(lowerDetails, "invalid refab cli json")
		or string.find(lowerDetails, "can't parse json")
		or string.find(lowerDetails, "cannot parse json")
		or string.find(lowerDetails, "http 404")
		or string.find(lowerDetails, "http 405")
		or string.find(lowerDetails, "http 500")
	then
		reason = "Something else may be running on Refab's local port."
		action = "Stop the process using port 34874, then start Refab with `refab run`."
	elseif string.find(lowerDetails, "connection")
		or string.find(lowerDetails, "connect")
		or string.find(lowerDetails, "refused")
		or string.find(lowerDetails, "timed")
		or string.find(lowerDetails, "failed")
		or string.find(lowerDetails, "not running")
	then
		reason = "Refab CLI does not look like it is running."
	end

	if details == "" then
		return reason .. "\n" .. action
	end

	return reason .. "\n" .. action .. "\n\nDetails: " .. details
end

function MainWindow.new(plugin: Plugin, exportService: any, importService: any, _projectSettings: any, helperClient: any): MainWindow
	local savedOpen = plugin:GetSetting(Settings.WindowOpenSetting) == true
	local widgetInfo = DockWidgetPluginGuiInfo.new(
		Enum.InitialDockState.Right,
		savedOpen,
		false,
		420,
		640,
		340,
		500
	)

	local widget = plugin:CreateDockWidgetPluginGuiAsync(Settings.WidgetId, widgetInfo)
	local titleText = Settings.PluginName .. " v" .. Settings.PluginVersion
	widget.Title = titleText
	widget.Name = Settings.WidgetId

	local root = Instance.new("Frame")
	root.Name = "Root"
	root.Size = UDim2.fromScale(1, 1)
	root.BackgroundColor3 = Color3.fromRGB(245, 245, 245)
	root.BorderSizePixel = 0
	root.Parent = widget

	local padding = Instance.new("UIPadding")
	padding.PaddingTop = UDim.new(0, 12)
	padding.PaddingBottom = UDim.new(0, 12)
	padding.PaddingLeft = UDim.new(0, 12)
	padding.PaddingRight = UDim.new(0, 12)
	padding.Parent = root

	local helperFrame = Instance.new("Frame")
	helperFrame.Name = "HelperPanel"
	helperFrame.Position = UDim2.new(0, 0, 0, 0)
	helperFrame.Size = UDim2.new(1, 0, 0, 64)
	helperFrame.BackgroundColor3 = Color3.fromRGB(238, 238, 238)
	helperFrame.BorderColor3 = Color3.fromRGB(205, 205, 205)
	helperFrame.BorderSizePixel = 1
	helperFrame.Parent = root
	addCorner(helperFrame, 10)

	local helperPadding = Instance.new("UIPadding")
	helperPadding.PaddingTop = UDim.new(0, 6)
	helperPadding.PaddingBottom = UDim.new(0, 6)
	helperPadding.PaddingLeft = UDim.new(0, 8)
	helperPadding.PaddingRight = UDim.new(0, 8)
	helperPadding.Parent = helperFrame

	local helperState = createLabel("", 13, true)
	helperState.Position = UDim2.new(0, 0, 0, 0)
	helperState.Size = UDim2.new(1, -112, 0, 20)
	helperState.TextColor3 = Color3.fromRGB(90, 90, 90)
	helperState.Parent = helperFrame

	local connectButton = Button.create({ text = "Connect", height = 28, accent = true })
	connectButton.Position = UDim2.new(1, -104, 0, 0)
	connectButton.Size = UDim2.new(0, 104, 0, 28)
	connectButton.Parent = helperFrame

	local helperProject = createLabel("Project: -", 13, false)
	helperProject.Position = UDim2.new(0, 0, 0, 20)
	helperProject.Size = UDim2.new(1, -112, 0, 18)
	helperProject.Parent = helperFrame

	local placeLabel = createLabel("Place", 12, true)
	placeLabel.Position = UDim2.new(0, 0, 0, 40)
	placeLabel.Size = UDim2.new(0, 38, 0, 18)
	placeLabel.TextColor3 = Color3.fromRGB(85, 85, 85)
	placeLabel.Visible = false
	placeLabel.Parent = helperFrame

	local placeButton = Button.create({ text = "-", height = 24 })
	placeButton.Position = UDim2.new(0, 42, 0, 37)
	placeButton.Size = UDim2.new(1, -154, 0, 24)
	placeButton.BackgroundColor3 = Color3.fromRGB(255, 255, 255)
	placeButton.BorderColor3 = Color3.fromRGB(175, 175, 175)
	placeButton.TextColor3 = Color3.fromRGB(45, 45, 45)
	placeButton.TextSize = 13
	placeButton.TextXAlignment = Enum.TextXAlignment.Left
	placeButton.Visible = false
	placeButton.Parent = helperFrame
	addStroke(placeButton, Color3.fromRGB(158, 158, 158), 1)

	local placeButtonPadding = Instance.new("UIPadding")
	placeButtonPadding.PaddingLeft = UDim.new(0, 8)
	placeButtonPadding.PaddingRight = UDim.new(0, 8)
	placeButtonPadding.Parent = placeButton

	local placeMenu = Instance.new("Frame")
	placeMenu.Name = "PlaceMenu"
	placeMenu.Position = UDim2.new(0, 54, 0, 78)
	placeMenu.Size = UDim2.new(1, -166, 0, 0)
	placeMenu.BackgroundColor3 = Color3.fromRGB(255, 255, 255)
	placeMenu.BorderColor3 = Color3.fromRGB(190, 190, 190)
	placeMenu.BorderSizePixel = 1
	placeMenu.Visible = false
	placeMenu.ZIndex = 20
	placeMenu.Parent = root
	addCorner(placeMenu, 8)
	addStroke(placeMenu, Color3.fromRGB(158, 158, 158), 1)

	local placeMenuLayout = Instance.new("UIListLayout")
	placeMenuLayout.FillDirection = Enum.FillDirection.Vertical
	placeMenuLayout.SortOrder = Enum.SortOrder.LayoutOrder
	placeMenuLayout.Parent = placeMenu

	local tabs = Instance.new("Frame")
	tabs.Name = "Tabs"
	tabs.Position = UDim2.new(0, 0, 0, 72)
	tabs.Size = UDim2.new(1, 0, 0, 28)
	tabs.BackgroundTransparency = 1
	tabs.Visible = false
	tabs.Parent = root

	local tabLayout = Instance.new("UIListLayout")
	tabLayout.FillDirection = Enum.FillDirection.Horizontal
	tabLayout.Padding = UDim.new(0, 6)
	tabLayout.SortOrder = Enum.SortOrder.LayoutOrder
	tabLayout.Parent = tabs

	local importTab = createTab("To Roblox")
	importTab.Parent = tabs

	local exportTab = createTab("To Local")
	exportTab.Parent = tabs

	local content = Instance.new("Frame")
	content.Name = "Content"
	content.Position = UDim2.new(0, 0, 0, 110)
	content.Size = UDim2.new(1, 0, 1, -110)
	content.BackgroundTransparency = 1
	content.Visible = false
	content.Parent = root

	local statePanel = Instance.new("Frame")
	statePanel.Name = "StatePanel"
	statePanel.Position = UDim2.new(0, 0, 0, 110)
	statePanel.Size = UDim2.new(1, 0, 1, -110)
	statePanel.BackgroundColor3 = Color3.fromRGB(255, 255, 255)
	statePanel.BorderColor3 = Color3.fromRGB(205, 205, 205)
	statePanel.BorderSizePixel = 1
	statePanel.Visible = false
	statePanel.Parent = root
	addCorner(statePanel, 10)

	local stateContent = Instance.new("Frame")
	stateContent.Name = "Content"
	stateContent.AnchorPoint = Vector2.new(0.5, 0.5)
	stateContent.Position = UDim2.fromScale(0.5, 0.5)
	stateContent.Size = UDim2.new(1, -48, 0, 156)
	stateContent.BackgroundTransparency = 1
	stateContent.Parent = statePanel

	local stateContentLayout = Instance.new("UIListLayout")
	stateContentLayout.FillDirection = Enum.FillDirection.Vertical
	stateContentLayout.HorizontalAlignment = Enum.HorizontalAlignment.Center
	stateContentLayout.VerticalAlignment = Enum.VerticalAlignment.Center
	stateContentLayout.Padding = UDim.new(0, 10)
	stateContentLayout.SortOrder = Enum.SortOrder.LayoutOrder
	stateContentLayout.Parent = stateContent

	local stateTitle = Instance.new("TextLabel")
	stateTitle.Name = "Title"
	stateTitle.LayoutOrder = 1
	stateTitle.Size = UDim2.new(1, 0, 0, 28)
	stateTitle.BackgroundTransparency = 1
	stateTitle.Text = ""
	stateTitle.TextColor3 = Color3.fromRGB(45, 45, 45)
	stateTitle.TextSize = 20
	stateTitle.Font = Enum.Font.SourceSansSemibold
	stateTitle.TextXAlignment = Enum.TextXAlignment.Center
	stateTitle.TextTruncate = Enum.TextTruncate.AtEnd
	stateTitle.Parent = stateContent

	local stateBody = Instance.new("TextLabel")
	stateBody.Name = "Body"
	stateBody.LayoutOrder = 2
	stateBody.Size = UDim2.new(1, 0, 0, 76)
	stateBody.BackgroundTransparency = 1
	stateBody.Text = ""
	stateBody.TextColor3 = Color3.fromRGB(90, 90, 90)
	stateBody.TextSize = 14
	stateBody.Font = Enum.Font.SourceSans
	stateBody.TextWrapped = true
	stateBody.TextXAlignment = Enum.TextXAlignment.Center
	stateBody.TextYAlignment = Enum.TextYAlignment.Center
	stateBody.Parent = stateContent

	local stateActions = Instance.new("Frame")
	stateActions.Name = "Actions"
	stateActions.LayoutOrder = 3
	stateActions.Size = UDim2.new(1, 0, 0, 32)
	stateActions.BackgroundTransparency = 1
	stateActions.Visible = false
	stateActions.Parent = stateContent

	local stateActionsLayout = Instance.new("UIListLayout")
	stateActionsLayout.FillDirection = Enum.FillDirection.Horizontal
	stateActionsLayout.HorizontalAlignment = Enum.HorizontalAlignment.Center
	stateActionsLayout.VerticalAlignment = Enum.VerticalAlignment.Center
	stateActionsLayout.Padding = UDim.new(0, 8)
	stateActionsLayout.SortOrder = Enum.SortOrder.LayoutOrder
	stateActionsLayout.Parent = stateActions

	local stateCancelButton = Button.create({ text = "Cancel", height = 32 })
	stateCancelButton.Size = UDim2.new(0, 96, 0, 32)
	stateCancelButton.Parent = stateActions

	local stateConfirmButton = Button.create({ text = "Connect Anyway", height = 32, accent = true })
	stateConfirmButton.Size = UDim2.new(0, 132, 0, 32)
	stateConfirmButton.Parent = stateActions

	local self = setmetatable({
		_plugin = plugin,
		_widget = widget,
		_exportView = nil,
		_importView = nil,
		_content = content,
		_tabs = tabs,
		_statePanel = statePanel,
		_stateTitle = stateTitle,
		_stateBody = stateBody,
		_stateActions = stateActions,
		_stateCancelButton = stateCancelButton,
		_stateConfirmButton = stateConfirmButton,
		_exportTab = exportTab,
		_importTab = importTab,
		_helperState = helperState,
		_helperProject = helperProject,
		_placeLabel = placeLabel,
		_placeButton = placeButton,
		_placeMenu = placeMenu,
		_connectButton = connectButton,
		_connected = false,
		_places = {},
		_selectedPlaceName = nil,
		_confirmedPlaceMismatches = {},
		_refreshHelper = nil,
		_mode = "Import",
	}, MainWindow)

	local function showMainUi()
		placeMenu.Visible = false
		stateActions.Visible = false
		tabs.Visible = true
		content.Visible = true
		statePanel.Visible = false
	end

	local function showEmptyState(title: string?, body: string?, issue: boolean?)
		placeMenu.Visible = false
		stateActions.Visible = false
		tabs.Visible = false
		content.Visible = false
		if not title or title == "" then
			statePanel.Visible = false
			return
		end
		statePanel.Visible = true
		stateTitle.Text = title
		stateTitle.TextColor3 = if issue then Color3.fromRGB(150, 74, 28) else Color3.fromRGB(45, 45, 45)
		stateBody.Text = body or ""
	end

	local function setStatus(message: string, isError: boolean?)
		if isError then
			showEmptyState("Needs attention", message, true)
		end
	end

	local function applyMetadataStatus(metadata: any?)
		local message = metadataIssueMessage(metadata)
		if message then
			helperState.Text = message
			helperState.TextColor3 = Color3.fromRGB(170, 120, 0)
		else
			helperState.Text = titleText
			helperState.TextColor3 = Color3.fromRGB(20, 130, 70)
		end
	end

	local function isMismatchConfirmed(placeName: string?): boolean
		return typeof(placeName) == "string" and self._confirmedPlaceMismatches[placeName] == true
	end

	local updatePlaceButton: () -> () = function() end

	local function showPlaceMismatchConfirm(placeName: string, message: string)
		showEmptyState(
			"Place mismatch",
			message .. "\n\nConnect anyway for this Studio session?",
			true
		)
		stateActions.Visible = true
		stateCancelButton.MouseButton1Click:Once(function()
			stateActions.Visible = false
			self._selectedPlaceName = nil
			helperClient:setPlace(nil)
			updatePlaceButton()
			showEmptyState("Choose a place", "Select which configured place this Studio place should sync with.", true)
		end)
		stateConfirmButton.MouseButton1Click:Once(function()
			self._confirmedPlaceMismatches[placeName] = true
			stateActions.Visible = false
			helperClient:setPlace(placeName)
			updatePlaceButton()
			showMainUi()
			self:setMode(self._mode)
		end)
	end

	updatePlaceButton = function()
		if not self._connected then
			placeLabel.Visible = false
			placeButton.Visible = false
			placeMenu.Visible = false
			return
		end

		placeLabel.Visible = #self._places > 0
		placeButton.Visible = #self._places > 0
		local selectedPlace = findPlaceByName(self._places, self._selectedPlaceName)
		local idText = if selectedPlace and selectedPlace.placeId then "  #" .. tostring(selectedPlace.placeId) else ""
		placeButton.Text = if self._selectedPlaceName then tostring(self._selectedPlaceName) .. idText else "Choose place"
		placeButton.AutoButtonColor = #self._places > 0
		placeButton.BackgroundColor3 = if self._selectedPlaceName then Color3.fromRGB(255, 255, 255) else Color3.fromRGB(255, 248, 224)
	end

	local setSelectedPlace: ((string?) -> ())?

	local function renderPlaceMenu()
		for _, child in placeMenu:GetChildren() do
			if child:IsA("GuiButton") then
				child:Destroy()
			end
		end

		local rowHeight = 28
		placeMenu.Size = UDim2.new(1, -166, 0, math.min(#self._places, 5) * rowHeight)

		for index, place in self._places do
			local placeName = tostring(place.name or "")
			local row = Button.create({ text = "", height = rowHeight })
			row.Name = "PlaceOption_" .. placeName
			row.LayoutOrder = index
			row.Size = UDim2.new(1, 0, 0, rowHeight)
			row.BackgroundColor3 = if placeName == self._selectedPlaceName then Color3.fromRGB(232, 242, 252) else Color3.fromRGB(255, 255, 255)
			row.BorderSizePixel = 0
			row.Text = ""
			row.ZIndex = 21
			row.Parent = placeMenu

			if index < #self._places then
				local separator = Instance.new("Frame")
				separator.Name = "Separator"
				separator.AnchorPoint = Vector2.new(0, 1)
				separator.Position = UDim2.new(0, 8, 1, 0)
				separator.Size = UDim2.new(1, -16, 0, 1)
				separator.BackgroundColor3 = Color3.fromRGB(230, 230, 230)
				separator.BorderSizePixel = 0
				separator.ZIndex = 22
				separator.Parent = row
			end

			local label = createLabel(placeName, 13, placeName == self._selectedPlaceName)
			label.Position = UDim2.new(0, 10, 0, 0)
			label.Size = UDim2.new(1, -104, 1, 0)
			label.TextColor3 = Color3.fromRGB(35, 35, 35)
			label.ZIndex = 22
			label.Parent = row

			local placeIdLabel = createLabel(if place.placeId then "#" .. tostring(place.placeId) else "manual", 12, false)
			placeIdLabel.Position = UDim2.new(1, -96, 0, 0)
			placeIdLabel.Size = UDim2.new(0, 86, 1, 0)
			placeIdLabel.TextXAlignment = Enum.TextXAlignment.Right
			placeIdLabel.TextColor3 = if place.placeId then Color3.fromRGB(90, 90, 90) else Color3.fromRGB(170, 120, 0)
			placeIdLabel.ZIndex = 22
			placeIdLabel.Parent = row

			row.MouseButton1Click:Connect(function()
				placeMenu.Visible = false
				if setSelectedPlace then
					setSelectedPlace(placeName)
				end
				local mismatch = placeIdMismatch(findPlaceByName(self._places, self._selectedPlaceName))
				if mismatch and not isMismatchConfirmed(self._selectedPlaceName) then
					showPlaceMismatchConfirm(placeName, mismatch)
				elseif self._selectedPlaceName then
					showMainUi()
					self:setMode(self._mode)
				else
					showEmptyState("Choose a place", "Select which configured place this Studio place should sync with.", true)
				end
			end)
		end
	end

	setSelectedPlace = function(placeName: string?)
		self._selectedPlaceName = placeName
		helperClient:setPlace(placeName)
		updatePlaceButton()
	end

	local function refreshHelper(showStatus: boolean?)
		if showStatus then
			self._connected = false
			showEmptyState("Connecting...", "Checking Refab CLI at " .. Settings.HelperBaseUrl, false)
			connectButton.Text = "Connecting..."
		end

		local helperStatus = helperClient:getStatus()
		if helperStatus.ok then
			self._connected = true
			self._places = if typeof(helperStatus.places) == "table" then helperStatus.places else {}
			if not self._selectedPlaceName or findPlaceIndex(self._places, self._selectedPlaceName) == 0 then
				self._selectedPlaceName = chooseDefaultPlace(self._places)
			end
			helperClient:setPlace(self._selectedPlaceName)
			applyMetadataStatus(helperStatus.metadata)
			helperProject.Text = "Project: " .. tostring(helperStatus.projectRoot or "-")
			updatePlaceButton()
			connectButton.Text = "Disconnect"
			connectButton.BackgroundColor3 = Color3.fromRGB(225, 225, 225)
			connectButton.BorderColor3 = Color3.fromRGB(150, 150, 150)
			connectButton.TextColor3 = Color3.fromRGB(35, 35, 35)
			local mismatch = placeIdMismatch(findPlaceByName(self._places, self._selectedPlaceName))
			if not self._selectedPlaceName and #self._places > 1 then
				helperState.TextColor3 = Color3.fromRGB(170, 120, 0)
				showEmptyState("Choose a place", "Select which configured place this Studio place should sync with.", true)
				return
			elseif mismatch and not isMismatchConfirmed(self._selectedPlaceName) then
				helperState.TextColor3 = Color3.fromRGB(170, 120, 0)
				showPlaceMismatchConfirm(self._selectedPlaceName :: string, mismatch)
				return
			end
			showMainUi()
			self:setMode(self._mode)
		else
			self._connected = false
			if showStatus then
				showEmptyState("Could not connect", formatConnectIssue(helperStatus.message), true)
			else
				showEmptyState(nil, nil, false)
			end
			setTabCounts(importTab, 0, 0)
			setTabCounts(exportTab, 0, 0)
			if self._importView then
				self._importView.reset()
			end
			if self._exportView then
				self._exportView.reset()
			end
			helperState.Text = titleText
			helperState.TextColor3 = Color3.fromRGB(150, 74, 28)
			helperProject.Text = "Project: -"
			self._places = {}
			self._selectedPlaceName = nil
			self._confirmedPlaceMismatches = {}
			helperClient:setPlace(nil)
			updatePlaceButton()
			connectButton.Text = "Connect"
			connectButton.BackgroundColor3 = Color3.fromRGB(40, 105, 170)
			connectButton.BorderColor3 = Color3.fromRGB(28, 82, 138)
			connectButton.TextColor3 = Color3.fromRGB(255, 255, 255)
		end
	end

	self._refreshHelper = refreshHelper
	widget:GetPropertyChangedSignal("Enabled"):Connect(function()
		plugin:SetSetting(Settings.WindowOpenSetting, widget.Enabled)
		if widget.Enabled then
			refreshHelper(false)
		end
	end)

	task.spawn(function()
		while widget.Parent do
			task.wait(4)
			if widget.Enabled and self._connected then
				local helperStatus = helperClient:getStatus()
				if helperStatus.ok then
					applyMetadataStatus(helperStatus.metadata)
				end
			end
		end
	end)

	connectButton.MouseButton1Click:Connect(function()
		if self._connected then
			self._connected = false
			showEmptyState(nil, nil, false)
			setTabCounts(importTab, 0, 0)
			setTabCounts(exportTab, 0, 0)
			if self._importView then
				self._importView.reset()
			end
			if self._exportView then
				self._exportView.reset()
			end
			helperState.Text = titleText
			helperState.TextColor3 = Color3.fromRGB(90, 90, 90)
			helperProject.Text = "Project: -"
			self._places = {}
			self._selectedPlaceName = nil
			self._confirmedPlaceMismatches = {}
			helperClient:setPlace(nil)
			updatePlaceButton()
			connectButton.Text = "Connect"
			connectButton.BackgroundColor3 = Color3.fromRGB(40, 105, 170)
			connectButton.BorderColor3 = Color3.fromRGB(28, 82, 138)
			connectButton.TextColor3 = Color3.fromRGB(255, 255, 255)
			return
		end

		refreshHelper(true)
	end)

	placeButton.MouseButton1Click:Connect(function()
		if not self._connected or #self._places == 0 then
			return
		end

		renderPlaceMenu()
		placeMenu.Visible = not placeMenu.Visible
	end)

	self._exportView = ExportView.create(exportService, setStatus, function(newCount: number, changedCount: number)
		setTabCounts(exportTab, newCount, changedCount)
	end)
	self._exportView.root.Parent = content

	self._importView = ImportView.create(importService, setStatus, function(newCount: number, changedCount: number)
		setTabCounts(importTab, newCount, changedCount)
	end)
	self._importView.root.Parent = content

	exportTab.MouseButton1Click:Connect(function()
		self:setMode("Export")
	end)

	importTab.MouseButton1Click:Connect(function()
		self:setMode("Import")
	end)

	refreshHelper(false)
	self:setMode("Import")
	return self
end

function MainWindow:setMode(mode: "Export" | "Import")
	self._mode = mode
	local showingExport = mode == "Export"
	if self._exportView then
		self._exportView.root.Visible = showingExport
		if self._connected and showingExport then
			self._exportView.refresh()
		end
	end
	if self._importView then
		self._importView.root.Visible = not showingExport
		if self._connected and not showingExport then
			self._importView.refresh()
		end
	end

	setTabSelected(self._exportTab, showingExport)
	setTabSelected(self._importTab, not showingExport)
end

function MainWindow:setEnabled(enabled: boolean)
	self._widget.Enabled = enabled
	self._plugin:SetSetting(Settings.WindowOpenSetting, enabled)
	if enabled and self._refreshHelper then
		self._refreshHelper(false)
	end
end

function MainWindow:isEnabled(): boolean
	return self._widget.Enabled
end

return MainWindow
