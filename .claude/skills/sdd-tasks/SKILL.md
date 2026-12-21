---
name: sdd-tasks
description: "Generar las tareas (speckit-tasks con sonnet)"
argument-hint: "Restricciones (opcional)"
model: sonnet
context: fork
background: false
disable-model-invocation: true
---

Lee `.claude/skills/speckit-tasks/SKILL.md` y sigue sus instrucciones completas, como si
se hubiera invocado `/speckit-tasks`. No la invoques con la herramienta Skill.

Donde ese fichero diga `$ARGUMENTS`, usa esta entrada del usuario (puede estar vacía):

```text
$ARGUMENTS
```
