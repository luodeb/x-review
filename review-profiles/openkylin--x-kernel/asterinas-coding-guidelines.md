# Asterinas 编码规范

来源：https://github.com/asterinas/asterinas/tree/master/book/src/to-contribute/coding-guidelines

---

# 编码规范

本节描述 Asterinas 项目的编码和协作规范。
这些规范旨在保持代码清晰、一致、可维护、正确且高效。

关于各项规范的底层哲学、原则和质量标准，参见
**[规范编写方法](#规范编写方法)**。

规范分为以下几个部分：

- **[通用规范](#通用规范)** —
  与语言无关的命名、注释、布局、格式化和 API 设计指导。
- **[Rust 规范](#rust-规范)** —
  Rust 特定的命名、语言项和跨领域主题指导。
- **[Git 规范](#git-规范)** —
  提交规范和 Pull Request 惯例。
- **[测试规范](#测试规范)** —
  测试行为、断言、回归策略和清理。
- **[汇编规范](#汇编规范)** —
  `.S` 和 `global_asm!` 中关于段、函数元数据、标签和对齐的规范。

这些规范代表代码库的**期望状态**。
如果你在代码库中发现不符合规范的情况，欢迎修复代码以匹配规范。

---

# 通用规范

## 命名

### 描述性命名 (`descriptive-names`) {#descriptive-names}

选择在使用处能传达含义的名字。
避免单字母名称和有歧义的缩写。
优先使用完整单词而非晦涩的简写，
这样读者无需依赖上下文即可理解变量的用途。
在保证使用处无歧义的前提下，名称应尽可能短。

### 准确性命名 (`accurate-names`) {#accurate-names}

避免容易产生误导的名字。
如果一个名字可能被误解为错误的含义、行为或副作用，必须立即修正。

```rust
// 好 — 明显是一个计数
nr_deleted_watches: usize,
// 坏 — 看起来像一个集合
// 而不是一个数值计数器
deleted_watches: usize
```

选择能反映实际工作内容的动词。

```rust
impl PciCommonDevice {
    // 好 — 暗示涉及 MMIO 读取
    pub fn read_command(&self) -> Command { /* .. */ }
    // 坏 — 看起来像普通的字段访问
    pub fn command(&self) -> Command { /* .. */ }
}
```

```rust
mod char_device {
    // 好 — 暗示一次 O(n) 的收集操作
    pub fn collect_all() -> Vec<Arc<dyn Device>> { /* .. */ }
    // 坏 — 听起来像返回引用的访问器
    pub fn get_all() -> Vec<Arc<dyn Device>> { /* .. */ }
}
```

### 在名称中编码单位和重要属性 (`encode-units`) {#encode-units}

当类型无法表达单位时，名称必须表达。
内核代码涉及字节、页、帧、纳秒、时钟周期和扇区——
模糊的单位是真实 bug 的来源。

```text
// 好 — 单位明确
timeout_ns
offset_bytes
size_pages
delay_ms

// 坏 — 单位模糊
timeout
offset
size
delay
```

当语言类型系统可以强制执行单位时（如 newtype），优先使用。
当无法做到时，名称必须携带这些信息。

### 使用断言风格的布尔命名 (`bool-names`) {#bool-names}

布尔变量和函数应该读起来像事实断言。
使用 `is_`、`has_`、`can_`、`should_`、`was_` 或 `needs_` 前缀。
永远不要使用否定名称（`is_not_empty`、`no_error`）；
优先使用肯定形式（`is_empty`、`ok` 或 `succeeded`）。
当上下文明确时，裸名如 `found`、`done` 或 `ready` 是可接受的。

```rust
// 好 — 读起来像一个断言
fn is_page_aligned(&self) -> bool { ... }
fn has_permission(&self, perm: Permission) -> bool { ... }
let can_read = mode.is_readable();

// 坏 — 动词暗示一个动作，而不是查询
fn check_permission(&self, perm: Permission) -> bool { ... }
// 坏 — 否定名称
let is_not_empty = !buf.is_empty();
```

## 注释

### 优先使用语义换行 (`semantic-line-breaks`) {#semantic-line-breaks}

在 Markdown 和文档注释中，
在语义边界处插入换行符，
使每行承载一个连贯的意思。
至少在句子边界处换行。
对于较长的句子，也考虑在从句边界处换行。

语义换行使 diff 更小、审查更容易、合并冲突更少。

例外：主要只读的 RFC 文档可以使用常规的段落换行。

### 解释为什么，而不是做什么 (`explain-why`) {#explain-why}

注释应该解释代码背后的意图，
而不是重述代码做了什么。
如果注释只是在复述代码，它增加的是噪音而非洞察。

如果需要注释来解释代码做了什么，
首先尝试重写代码。
不要用好的注释来补偿坏的代码——
直接重写成清晰明了的代码。

### 记录设计决策 (`design-decisions`) {#design-decisions}

当代码做出了一个非显而易见的选择时——
特定的数据结构、锁策略、偏离 Linux 行为——
添加注释解释理由和考虑过的替代方案。
设计决策注释（"导演评论"）是最有价值的注释类型。

```rust
// 我们使用基数树而不是 HashMap
// 因为页错误处理程序的查找必须是 O(log n) 最坏情况。
// HashMap 给出 O(1) 平均但 O(n) 最坏（由于 rehashing），
// 这在页错误路径上是不可接受的。
```

### 引用规范和算法来源 (`cite-sources`) {#cite-sources}

当实现由外部规范或非平凡算法定义的行为时，
引用来源：相关的 POSIX 章节、Linux man page、
硬件参考手册或学术论文。

```rust
/// 保证原子写入管道的最大字节数。
///
/// 更多细节，参见 `PIPE_BUF` 的描述：
/// <https://man7.org/linux/man-pages/man7/pipe.7.html>。
const PIPE_BUF: usize = 4096;
```

## 布局

### 每个文件一个概念 (`one-concept-per-file`) {#one-concept-per-file}

当一个文件变得很长或包含多个不同概念时，拆分它。
每个主要数据结构、每个子系统入口点、每个重要抽象都应有自己的文件。

### 按自顶向下阅读组织代码 (`top-down-reading`) {#top-down-reading}

源文件应该从上到下阅读。
从高层入口点和核心流程开始。
将实现细节放在下面，
这样读者可以在深入底层辅助函数之前先理解全局。

### 将语句分组成逻辑段落 (`logical-paragraphs`) {#logical-paragraphs}

在函数内部，将相关语句分组为逻辑段落，用空行分隔。
每个段落应代表函数整体目的的一个子步骤。

对于长函数，当段落意图不明显时，
在每个段落的开头添加一行摘要注释。

## 格式化

### 统一格式化错误消息 (`error-message-format`) {#error-message-format}

以小写字母开头（除非第一个词是专有名词或标识符）。
要具体：优先用 "`len` 过大" 而非 "参数无效"。

对于系统调用错误，遵循 Linux man pages 中的风格和描述。

## API 设计

### 遵循熟悉的约定 (`familiar-conventions`) {#familiar-conventions}

优先使用用户已从 Rust 和 Linux 中了解的名称和 API 形态。
不要为众所周知的操作发明新术语。

```rust
// 好 — 遵循常见的 Rust 命名规范
pub fn len(&self) -> usize { ... }
pub fn as_ptr(&self) -> *const u8 { ... }

// 坏 — 常见操作的不熟悉同义词
pub fn length(&self) -> usize { ... }
pub fn to_pointer(&self) -> *const u8 { ... }
```

### 隐藏实现细节 (`hide-impl-details`) {#hide-impl-details}

不要通过公共 API（包括其文档）暴露内部实现细节。
模块的公共接口应只包含其消费者需要的内容。

### 在边界处验证，在内部信任 (`validate-at-boundaries`) {#validate-at-boundaries}

指定某些接口为验证边界。
在 Asterinas 中，syscall 入口点是主要边界：
所有用户提供的数据（指针、文件描述符、大小、标志、字符串）
必须在 syscall 边界处验证。
验证通过后，内部内核函数可以信任这些值而无需重新验证。

---

# Rust 规范

Asterinas 遵循 [Rust API 指南](https://rust-lang.github.io/api-guidelines/)
和以下项目特定的规范。

## 命名

### 遵循 Rust CamelCase 和缩写大写规则 (`camel-case-acronyms`) {#camel-case-acronyms}

类型名遵循 Rust 的 CamelCase 规范。
缩写按 Rust API 指南进行标题大小写处理：

```rust
// 好
IoMemoryArea
PciDeviceLocation
Nvme
Tcp

// 坏
IOMemoryArea
PCIDeviceLocation
NVMe
TCP
```

### 闭包变量以 `_fn` 结尾 (`closure-fn-suffix`) {#closure-fn-suffix}

持有闭包或函数指针的变量必须通过以 `_fn` 结尾来表明它们是可调用的。
把闭包变量当作数据对象会误导读者。

```rust
// 好 — 明显是一个可调用对象
let task_fn = self.func.take().unwrap();
let thread_fn = move || {
    let _ = oops::catch_panics_as_oops(task_fn);
    current_thread!().exit();
};
```

## 语言项

### 变量、表达式和语句

#### 引入解释性变量 (`explain-variables`) {#explain-variables}

通过将中间结果赋值给命名良好的变量来分解复杂表达式。
解释性变量将不透明的表达式转化为自文档化代码：

```rust
// 好 — 意图清晰
let is_page_aligned = addr % PAGE_SIZE == 0;
let is_within_range = addr < max_addr;
debug_assert!(is_page_aligned && is_within_range);

// 坏 — 读者必须解析整个表达式
debug_assert!(addr % PAGE_SIZE == 0 && addr < max_addr);
```

#### 使用块表达式限定临时状态的作用域 (`block-expressions`) {#block-expressions}

当临时变量只需要产生一个最终值时，使用块表达式。
这使临时状态保持局部，避免将一次性名称泄漏到外部作用域。

```rust
// 好 — 中间值限制在块作用域内
let socket_addr = {
    let bytes = read_bytes_from_user(addr, len as usize)?;
    parse_socket_addr(&bytes)?
};
connect(socket_addr)?;

// 坏 — 临时变量泄漏到外部作用域
let bytes = read_bytes_from_user(addr, len as usize)?;
let socket_addr = parse_socket_addr(&bytes)?;
connect(socket_addr)?;
```

#### 使用检查或饱和算术 (`checked-arithmetic`) {#checked-arithmetic}

对可能溢出的操作使用检查或饱和算术。
优先使用显式溢出处理而非静默回绕：

```rust
// 好 — 显式处理溢出
let total = base.checked_add(offset)
    .ok_or(Error::new(Errno::EOVERFLOW))?;

// 好 — 钳位而非回绕
let remaining = budget.saturating_sub(cost);

// 坏 — 在 release 构建中可能静默回绕
let total = base + offset;
```

如果回绕行为是有意的，
使用显式的 `wrapping_*` 或 `overflowing_*` 操作
并文档说明为什么回绕是正确的。

### 函数和方法

#### 最小化嵌套 (`minimize-nesting`) {#minimize-nesting}

最小化嵌套深度。
嵌套超过三层的代码应考虑重构。
每一层嵌套都会倍增读者的认知负担。

减少嵌套的技巧：
- 使用提前返回和守卫子句处理错误路径。
- 使用 `let...else` 折叠 `if let` 链。
- 使用 `?` 操作符传播错误。
- 使用 `continue` 跳过循环迭代。
- 将嵌套体提取到辅助函数中。

正常/预期的代码路径应该是首先可见的路径；
错误和边缘情况应该尽早处理并消除。

```rust
pub(crate) fn init() {
    let Some(framebuffer_arg) = boot_info().framebuffer_arg else {
        log::warn!("Framebuffer not found");
        return;
    };
    // ... 主逻辑在顶层
}
```

#### 保持函数小而聚焦 (`small-functions`) {#small-functions}

每个函数应该只做一件事，做好它，只做它。
如果你能从中提取出另一个函数，
且其名称不仅仅是对实现的复述，
那么原函数做了不止一件事。

不要混合抽象层级。
例如，syscall 处理函数应该读起来像规范；
字节级操作应该放在辅助函数中。

```rust
// 好 — 每个函数在一个抽象层级上操作
pub fn sys_connect(sockfd: i32, addr: Vaddr, len: u32) -> Result<()> {
    let socket = get_socket(sockfd)?;
    let remote_addr = parse_socket_addr(addr, len)?;
    socket.connect(remote_addr)
}

// 坏 — 混合高层逻辑与底层细节
pub fn sys_connect(sockfd: i32, addr: Vaddr, len: u32) -> Result<()> {
    let fd_table = current_process().fd_table().lock();
    let file = fd_table.get(sockfd).ok_or(Errno::EBADF)?;
    let socket = file.downcast_ref::<Socket>().ok_or(Errno::ENOTSOCK)?;
    let bytes = read_bytes_from_user(addr, len as usize)?;
    let family = u16::from_ne_bytes([bytes[0], bytes[1]]);
    // ... 30 多行字节解析 ...
}
```

#### 避免布尔参数 (`no-bool-args`) {#no-bool-args}

布尔参数在两种行为之间选择，
说明函数做了两件事。
拆分为两个函数或使用类型化的枚举。

```rust
// 好 — 两个独立的函数
fn read(&self, buf: &mut [u8]) -> Result<usize> { ... }
fn read_nonblocking(&self, buf: &mut [u8]) -> Result<usize> { ... }

// 好 — 类型化枚举
enum ReadMode { Blocking, NonBlocking }
fn read(&self, buf: &mut [u8], mode: ReadMode) -> Result<usize> { ... }

// 坏 — 布尔参数
fn read(&self, buf: &mut [u8], blocking: bool) -> Result<usize> { ... }
```

### 类型和 Trait

#### 使用类型强制不变量 (`rust-type-invariants`) {#rust-type-invariants}

利用类型系统使非法状态**不可表示**。

定义 newtype 来编码领域约束。

```rust
// 好 — `Nice` 值保证是有效的
pub struct Nice(NiceValue);
type NiceValue = RangedI8<-20, 19>;

// 坏 — `i8` 允许无效的 nice 值
pub type Nice = i8;
```

优先使用枚举而非裸整数和布尔标志。

```rust
// 好 — 访问模式受枚举约束
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessMode {
    O_RDONLY = 0,
    O_WRONLY = 1,
    O_RDWR = 2,
}

// 坏 — `u8` 允许无效值
pub type AccessMode = u8;
```

在必要时通过泛型参数编码不变量。

```rust
impl IoMem<Sensitive> {
    // 好 — 只有 unsafe 代码可以写入敏感 MMIO
    pub unsafe fn write_u32(&self, offset: usize, new_val: u32) { /* .. */ }
}

impl IoMem<Insensitive> {
    // 好 — 安全代码可以写入非敏感 MMIO
    pub fn write_u32(&self, offset: usize, new_val: u32) { /* .. */ }
}
```

#### 对封闭集合优先使用枚举而非 trait 对象 (`enum-over-dyn`) {#enum-over-dyn}

当变体集合已知且封闭时，
枚举通常比 `Box<dyn Trait>` 更好，
在性能和模式匹配表现力方面都更优。

```rust
// 好 — 封闭集合用枚举建模
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermStatus {
    Exited(u8),
    Killed(SigNum),
}
```

#### 通过 getter 封装字段 (`getter-encapsulation`) {#getter-encapsulation}

当简单的 getter 方法就能满足需求时，不要将字段设为 public。
getter 保留了命名灵活性并为未来的不变量留有余地。

```rust
// 好 — 字段私有，通过 getter 访问
pub struct Vma {
    perms: VmPerms,
}

impl Vma {
    pub fn perms(&self) -> VmPerms {
        self.perms
    }
}

// 坏 — 公共字段暴露了表示方式
pub struct Vma {
    pub perms: VmPerms,
}
```

### 注释和文档

#### 遵循 RFC 1574 摘要行规范 (`rfc1574-summary`) {#rfc1574-summary}

文档注释的第一行应该是第三人称单数现在时陈述
（"返回"、"创建"、"获取"），
简洁，且为一句话。

```rust
/// 返回映射的起始地址。
pub fn map_to_addr(&self) -> Vaddr {
    self.map_to_addr
}
```

#### 句子注释以标点结尾 (`comment-punctuation`) {#comment-punctuation}

如果注释行是一个完整的句子，以适当的标点符号结尾。
这提高了密集代码的可读性并避免碎片化的文字。

```rust
// 好 — 完整句子带标点。
// SAFETY: 指针来自一个活跃的分配。

// 坏 — 完整句子没有标点
// SAFETY: 指针来自一个活跃的分配
```

#### 用反引号包裹标识符 (`backtick-identifiers`) {#backtick-identifiers}

文档注释中的类型名、方法名和代码标识符
应用反引号包裹以便 rustdoc 渲染。
引用类型时，尽可能使用 rustdoc 链接（`[TypeName]`）。

```rust
/// 获取 [`SpinLock`] 并返回一个在 [`Drop`] 时释放锁的守卫。
///
/// 调用者不得在持有 [`RwMutex`] 时调用 `acquire` 以避免死锁。
pub fn acquire(&self) -> SpinLockGuard<'_, T> { ... }
```

#### 不要在文档注释中透露实现细节 (`no-impl-in-docs`) {#no-impl-in-docs}

文档注释应该描述 API **做什么**和**如何使用**，
而不是**内部如何实现**。

```rust
// 好 — 面向行为
/// 返回活跃连接的数量。

// 坏 — 泄露实现细节
/// 返回按套接字地址跟踪连接的内部 `HashMap` 的长度。
```

#### 为主要组件添加模块级文档 (`module-docs`) {#module-docs}

作为重要内核组件的模块文件
（如子系统入口点、主要数据结构、驱动程序）
应以 `//!` 注释开头，说明：
1. 模块做什么
2. 暴露的关键类型
3. 与相邻模块的关系

```rust
//! 虚拟内存区域 (VMA) 管理。
//!
//! 本模块定义 [`VmMapping`] 及相关类型，
//! 表示进程虚拟地址空间的连续区域。
//! VMA 由父模块中的 [`Vmar`] 树管理。
```

### 不安全代码

#### 证明每次 `unsafe` 使用的合理性 (`justify-unsafe-use`) {#justify-unsafe-use}

每个 `unsafe` 块必须有前置的 `// SAFETY:` 注释
证明操作为什么是安全的。
对于多条件不变量，使用编号列表：

```rust
// SAFETY:
// 1. 我们对当前上下文和下一个上下文都有独占访问权（见上文）。
// 2. 下一个上下文是有效的（因为它要么被正确初始化，
//    要么被之前的 `context_switch` 写入过）。
unsafe {
    context_switch(next_task_ctx_ptr, current_task_ctx_ptr);
}
```

#### 文档化安全性条件 (`document-safety-conds`) {#document-safety-conds}

所有 `unsafe` 函数和 trait
必须在文档注释中包含 `# Safety` 部分，
描述调用者必须遵守的条件、属性或不变量。
准确陈述调用者必须保证什么——
而不是实现细节或副作用。

```rust
/// 强制执行原子模式的守卫类型的标记 trait。
///
/// # Safety
///
/// 实现者必须确保在守卫类型存活期间原子模式被维持。
pub unsafe trait InAtomicMode: core::fmt::Debug {}
```

#### 在 `kernel/` 中禁止 unsafe 代码 (`deny-unsafe-kernel`) {#deny-unsafe-kernel}

`kernel/` 下的所有 crate 必须拒绝 unsafe：

```rust
#![deny(unsafe_code)]
```

只有 OSTD（`ostd/`）crate 可以包含 `unsafe` 代码。
如果 kernel crate 需要 unsafe 操作，
应在 OSTD 中以安全 API 的形式提供。

#### 在模块边界推理安全性 (`module-boundary-safety`) {#module-boundary-safety}

`unsafe` 块的安全性取决于可以访问相同私有状态的**所有**代码。
将 unsafe 抽象封装在尽可能小的模块中，
以最小化"审计面"。
同一模块中任何可以修改所依赖字段的代码
都是安全性论证的一部分。

```rust
// 好 — 小而聚焦的模块限制了审计面
mod frame_allocator {
    /// 不变量：`next` 始终是有效的帧索引。
    struct FrameAlloc {
        next: usize,
        // ...
    }

    impl FrameAlloc {
        pub fn alloc(&mut self) -> PhysAddr {
            // SAFETY: `next` 始终有效（见上方不变量）。
            // 只有本模块中的代码可以修改 `next`。
            unsafe { self.alloc_frame_unchecked(self.next) }
        }
    }
}
```

### 模块和 Crate

#### 默认使用最窄的可见性 (`narrow-visibility`) {#narrow-visibility}

从私有开始，
然后仅当实际的外部消费者需要时才扩大到 `pub(super)`、`pub(crate)` 或 `pub`。

```rust
// 好 — 限制在父模块内
pub(super) static I8042_CONTROLLER:
    Once<SpinLock<I8042Controller, LocalIrqDisabled>> = Once::new();

pub(super) fn init() -> Result<(), I8042ControllerError> {
    // ...
}

// 坏 — 不必要地宽
pub static I8042_CONTROLLER: ...
```

#### 使用父模块限定函数调用 (`qualified-fn-imports`) {#qualified-fn-imports}

从其他模块导入自由函数或静态/常量时，
导入**父模块**并通过它访问（`module::function()`、`module::CONSTANT`）。
不要直接按名称导入自由函数或静态量。

此规则适用于**自由函数和静态量/常量**。
类型、trait 和枚举变体仍应直接按名称导入。

```rust
// 好 — 模块限定的函数调用
use ostd::irq;
let guard = irq::disable_local();

// 好 — 模块限定的静态访问
use ostd::mm::kspace;
let base = kspace::LINEAR_MAPPING_BASE_VADDR;

// 坏 — 裸函数名；调用处不清楚来源
use ostd::irq::disable_local;
let guard = disable_local();
```

#### 使用工作区依赖 (`workspace-deps`) {#workspace-deps}

始终在工作区的 `[workspace.dependencies]` 表中声明共享依赖，
并在成员 crate 中用 `.workspace = true` 引用。

```toml
# 工作区根 Cargo.toml
[workspace.dependencies]
ostd = { version = "0.17.0", path = "ostd" }
bitflags = "2.6"

# 成员 crate 的 Cargo.toml
[dependencies]
ostd.workspace = true
bitflags.workspace = true
```

### 宏和属性

#### 谨慎使用 `#[expect(dead_code)]` (`expect-dead-code`) {#expect-dead-code}

死代码应尽量避免，因为
_(i)_ 它带来不必要的维护开销，且
_(ii)_ 其正确性只能通过手动且容易出错的审查来保证。

死代码仅在以下条件全部满足时才可接受：

1. 未来有一个**具体场景**会将死代码变为使用中的代码。
2. 语义足够**清晰**，即使没有使用场景也能理解。
3. 死代码足够**简单**，提交者和审查者都有信心不测试也能确认其正确性。
4. 它作为现有非死代码的对应部分存在。

#### 在最窄的作用域抑制 lint (`narrow-lint-suppression`) {#narrow-lint-suppression}

抑制 lint 时，抑制应影响尽可能小的作用域。
这使读者知道产生 lint 的确切位置，
并使后续提交者更容易维护抑制。

```rust
// 好 — 每个方法单独标记
trait SomeTrait {
    #[expect(dead_code)]
    fn foo();

    #[expect(dead_code)]
    fn bar();

    fn baz();
}

// 坏 — 整个 trait 被抑制
#[expect(dead_code)]
trait SomeTrait { ... }
```

#### 优先使用函数而非宏 (`macros-as-last-resort`) {#macros-as-last-resort}

优先使用函数和泛型而非宏。
宏虽然强大，但更难理解、调试、测试和格式化。
只有在类型系统或泛型无法表达需求时才使用宏
（如可变参数、编译时代码生成或 DSL 语法）。

```rust
// 好 — 泛型函数覆盖所有类型
fn align_up<T: Into<usize>>(val: T, align: usize) -> usize {
    let val = val.into();
    (val + align - 1) & !(align - 1)
}

// 坏 — 函数就能搞定的场景使用了宏
macro_rules! align_up {
    ($val:expr, $align:expr) => {
        ($val + $align - 1) & !($align - 1)
    };
}
```

## 专题

### 并发和竞态

并发代码的审查极为严格。
锁顺序、原子正确性、内存序和竞态条件分析都需要明确要求。

#### 建立并执行一致的加锁顺序 (`lock-ordering`) {#lock-ordering}

从不同代码路径以不同顺序获取两把锁是潜在的死锁。
必须建立并文档化层次化的加锁顺序。

```rust
pub(super) fn set_control(
    self: Arc<Self>,
    process: &Process,
) -> Result<()> {
    // 锁顺序：进程的组 -> session inner -> 作业控制
    let process_group_mut = process.process_group.lock();
    // ...
}
```

#### 持有自旋锁时禁止 I/O 或阻塞操作 (`no-io-under-spinlock`) {#no-io-under-spinlock}

在执行 I/O 或阻塞操作时持有自旋锁是死锁隐患。
使用睡眠互斥锁或重构为先释放锁。

```rust
// 好 — I/O 之前释放自旋锁
let data = {
    let guard = self.state.lock(); // state: SpinLock<...>
    guard.pending_data.clone()
};
self.device.write(&data)?;

// 坏 — 持有自旋锁时做 I/O
let guard = self.state.lock(); // state: SpinLock<...>
self.device.write(&guard.pending_data)?;
```

#### 不要随意使用原子操作 (`careful-atomics`) {#careful-atomics}

当多个原子字段必须协同更新时，使用锁。
只有在单个值真正独立时才使用原子操作。

```rust
// 好 — 锁保护相关字段
struct Stats {
    inner: SpinLock<StatsInner>,
}
struct StatsInner {
    total_bytes: u64,
    total_packets: u64,
}

// 坏 — 两个必须一致的原子变量
// 但可能被观察到不一致的状态
struct Stats {
    total_bytes: AtomicU64,
    total_packets: AtomicU64,
}
```

#### 临界区不得跨越锁边界被分割 (`atomic-critical-sections`) {#atomic-critical-sections}

必须原子的操作（检查 + 条件动作）
必须在同一次锁获取下完成。
将比较移出临界区是正确性 bug。

```rust
// 好 — 检查和动作在同一把锁下
let mut inner = self.inner.lock();
if inner.state == State::Ready {
    inner.state = State::Running;
    inner.start();
}

// 坏 — TOCTOU 竞态：状态可能在检查和动作之间改变
let is_ready = self.inner.lock().state == State::Ready;
if is_ready {
    self.inner.lock().state = State::Running;
    self.inner.lock().start();
}
```

### 防御性编程

#### 对仅用于正确性检查的断言使用 `debug_assert` (`debug-assert`) {#debug-assert}

验证在正确代码中不应失败的不变量的断言
应使用 `debug_assert!`，而非 `assert!`。
`debug_assert!` 在 release 构建中被编译掉，
因此检查在开发期间捕获 bug 而在生产中不花任何代价。

```rust
debug_assert!(self.align.is_multiple_of(PAGE_SIZE));
debug_assert!(self.align.is_power_of_two());
```

### 错误处理

#### 使用 `?` 传播错误 (`propagate-errors`) {#propagate-errors}

使用 `?` 操作符惯用地传播错误。
在内核代码中，当失败是合理可能性时，
`.unwrap()` 被拒绝。

```rust
// 好 — 用 ? 传播
let tsc_info = cpuid.get_tsc_info()?;
let frequency = tsc_info.nominal_frequency()?;

// 坏 — unwrap 隐藏了失败路径
let tsc_info = cpuid.get_tsc_info().unwrap();
```

### 日志

#### 仅使用 `log` crate 宏 (`log-crate-only`) {#log-crate-only}

项目标准化使用 [`log`](https://docs.rs/log) crate 的宏：
`trace!`、`debug!`、`info!`、`warn!`、`error!`。
自定义输出函数、`println!` 和手写的串口打印宏
在生产代码中不可接受。

#### 选择适当的日志级别 (`log-levels`) {#log-levels}

| 级别 | 用途 |
|------|------|
| `trace!` | 高频事件：每个中断、每个包、每次页错误。 |
| `debug!` | 开发诊断：状态转换、中间值。 |
| `info!` | 罕见的值得注意的事件：子系统初始化、配置变更。 |
| `warn!` | 可恢复的问题：走了降级路径、检测到废弃用法。 |
| `error!` | 严重故障：资源耗尽、运行时捕获的不变量违反。 |

每次 syscall 或每个时钟节拍都会触发的日志语句必须使用 `trace!`，而非 `debug!`。

### 内存和资源管理

#### 所有资源获取和释放使用 RAII (`raii`) {#raii}

资源——IRQ 启用/禁用状态、端口号、文件句柄、DMA 缓冲区、锁守卫——
必须使用 `Drop` trait 进行自动清理。
手动 `enable()`/`disable()` 调用对被拒绝。

```rust
// 好 — RAII 守卫确保 IRQ 被重新启用
fn disable_local() -> DisabledLocalIrqGuard { ... }

impl Drop for DisabledLocalIrqGuard {
    fn drop(&mut self) {
        enable_local_irqs();
    }
}

// 坏 — 调用者可能忘记重新启用
fn disable_local_irqs() { ... }
fn enable_local_irqs() { ... }
```

### 性能

#### 热路径上避免 O(n) 算法 (`no-linear-hot-paths`) {#no-linear-hot-paths}

系统调用分发、调度器入队和频繁的查询操作
不得引入 O(n) 复杂度，
其中 n 是可以很大的量（进程数、文件描述符数等）。
要求使用次线性替代方案。

#### 最小化不必要的拷贝和分配 (`minimize-copies`) {#minimize-copies}

额外的数据拷贝——
写入前序列化到栈缓冲区、
在 `&` 引用就够用时克隆 `Arc`、
在迭代器就行时收集到 `Vec`——
都应该避免。

#### 没有证据就不要过早优化 (`no-premature-optimization`) {#no-premature-optimization}

性能优化必须有数据支撑。
引入复杂性来解决不存在的问题是被拒绝的。
如果你声称改动提升了性能，拿出数据来。

---

# Git 规范

### 使用祈使句、描述性的主题行 (`imperative-subject`) {#imperative-subject}

以祈使语气编写提交消息，
主题行不超过 72 个字符。
用反引号包裹标识符。

常用的前缀：

- `Fix` — 修正 bug
- `Add` — 引入新功能
- `Remove` — 删除代码或功能
- `Refactor` — 不改变行为的重构
- `Rename` — 更改文件、模块或符号的名称
- `Implement` — 添加新的子系统或特性
- `Enable` — 启用之前禁用的功能
- `Clean up` — 不涉及功能变更的小清理
- `Bump` — 更新依赖版本

### 每个提交一个逻辑变更 (`atomic-commits`) {#atomic-commits}

每个提交应代表一个逻辑变更。
不要在单个提交中混合不相关的变更。

### 将重构与功能分离 (`refactor-then-feature`) {#refactor-then-feature}

如果功能需要预备性的重构，
将重构放在功能提交之前的独立提交中。

### 保持 Pull Request 聚焦 (`focused-prs`) {#focused-prs}

保持 Pull Request 聚焦于单一主题。
混合 bug 修复、重构和新功能的 PR 难以审查。

---

# 测试规范

### 每个 bug 修复添加回归测试 (`add-regression-tests`) {#add-regression-tests}

修复 bug 时，应该附带一个能捕获该 bug 的测试。
在注释中包含 issue 编号，以便未来的读者可以恢复原始上下文。

### 测试用户可见的行为，而非内部实现 (`test-visible-behavior`) {#test-visible-behavior}

测试应验证可观察的、面向用户的结果。
优先通过公共 API 测试，而非在测试代码中暴露内部常量。

### 使用断言宏，而非手动检查 (`use-assertions`) {#use-assertions}

使用语言或框架提供的断言辅助工具，
而非打印值并手动检查输出。

### 每次测试后清理资源 (`test-cleanup`) {#test-cleanup}

始终在测试后清理资源：
关闭文件描述符、删除临时文件、对子进程调用 `waitpid`。
残留资源可能导致后续测试的不稳定失败。

---

# 汇编规范

### 使用正确的段指令 (`asm-section-directives`) {#asm-section-directives}

内置段使用短指令（如 `.text`）。
自定义段使用带标志和类型的 `.section` 指令。

### 为可被 Rust 调用的函数添加 `.type` 和 `.size` (`asm-type-and-size`) {#asm-type-and-size}

可以从 Rust 代码调用的函数应包含 `.type` 和 `.size` 指令。
这为调试器提供了更好的函数理解。

### 使用唯一的标签前缀避免名称冲突 (`asm-label-prefixes`) {#asm-label-prefixes}

Rust crate 是单个翻译单元，
因此同一 crate 内不同模块中的 `global_asm!` 标签
共享同一个全局命名空间。
添加自定义前缀以避免名称冲突。

### 优先使用 `.balign` 而非 `.align` (`asm-prefer-balign`) {#asm-prefer-balign}

`.align` 指令的行为因架构而异——
某些指定字节数，某些指定 2 的幂。
使用 `.balign` 以获得明确的字节对齐。

---

# 规范编写方法

## 哲学

### 最小化理解时间

代码的编写应最小化他人完全理解它所需的时间。
这是可读性的基本定理，也是本项目代码质量的唯一最重要衡量标准。
"他人"包括未来的你。

代码被阅读的次数远多于被编写的次数。
如果一种技术使代码更短但更难一眼看懂，选择清晰而非简洁。

### 管理复杂性是首要技术使命

没有人能在头脑中装下整个现代程序。
软件构建中每种技术——分解、命名、封装、抽象——的目的
都是将复杂问题分解为简单的部分，
使你可以安全地一次专注于一件事。

### 工匠精神

干净的代码看起来像是关心代码的人写的。
专业精神意味着永远不会故意留下混乱。
快速前进的唯一方法就是始终保持代码干净。

### 持续改进

让代码比你发现时更干净。
小的、持续的改进——
重命名变量、提取函数、消除重复——
防止代码随时间腐化。

## 原则

### 单一职责

每个模块、类型或函数应该有且仅有一个变更理由。
如果你不能不用"和"、"或"或"但是"来描述一个单元做了什么，
它就有太多职责了。

### 不要重复自己 (DRY)

每一份知识应该有一个单一的、无歧义的表示。
重复损害可读性和可维护性。
当相同模式出现三次或更多时，消除重复。

### 信息隐藏

将设计决策隐藏在定义良好的接口后面。
模块的公共接口应只包含消费者需要的内容。

### 最少惊讶

函数、类型和 API 的行为应该如其名称和签名所暗示的那样。
当一个显而易见的行为没有被实现时，
读者会失去对代码库的信任。

### 一致性

在整个代码库中以相同的方式做相似的事情。
一致性减少了惊讶和认知负担，
即使两种方法客观上都不更优。
当已有约定存在时，遵循它。

### 测试作为信心来源

测试的存在是为了使变更安全。
一个全面的测试套件应该给开发者信心：
通过的运行意味着系统工作正常，
失败的运行精确定位了什么坏了。

### Rust 原生方式

Asterinas 受 Linux 启发但不是 C 的移植。
语言塑造了我们思考问题的方式：
C 代码依赖约定和手动纪律
（返回值检查、配对的初始化/清理、头文件契约），
而 Rust 提供编译器强制的零开销抽象
（`?` 操作符、RAII、trait bounds）。

从 Linux 的设计学习，而非其惯用法。
结果应该读起来像地道的 Rust，
而非用 Rust 语法写的 C。
